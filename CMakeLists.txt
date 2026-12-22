cmake_minimum_required(VERSION 3.20)

# ── Version: version.yaml is the single source ("1.0-dev.9" → 1.0.9) ─────────────────────────
file(READ "${CMAKE_CURRENT_SOURCE_DIR}/version.yaml" VIGIL_VERSION_YAML)
string(REGEX MATCH "version:[ ]*'?([^'\r\n]+)'?" _ "${VIGIL_VERSION_YAML}")
set(VIGIL_VERSION_STRING "${CMAKE_MATCH_1}")
string(REGEX MATCH "^([0-9]+)\\.([0-9]+)" _ "${VIGIL_VERSION_STRING}")
set(VIGIL_VERSION_MAJOR "${CMAKE_MATCH_1}")
set(VIGIL_VERSION_MINOR "${CMAKE_MATCH_2}")
string(REGEX MATCH "([0-9]+)$" _ "${VIGIL_VERSION_STRING}")
set(VIGIL_VERSION_PATCH "${CMAKE_MATCH_1}")
if(NOT VIGIL_VERSION_MAJOR)
    set(VIGIL_VERSION_MAJOR 0)
    set(VIGIL_VERSION_MINOR 0)
endif()
if(NOT VIGIL_VERSION_PATCH)
    set(VIGIL_VERSION_PATCH 0)
endif()

# ── Build ID: ties Vigil.exe to the Vigil.dll it embeds (docs/RELEASE_PROCESS.md) ─────────────
# <commit>.<UTC configure time>. CI passes VIGIL_BUILD_COMMIT; locally git is asked.
if(DEFINED ENV{GITHUB_SHA})
    string(SUBSTRING "$ENV{GITHUB_SHA}" 0 10 VIGIL_BUILD_COMMIT)
else()
    execute_process(COMMAND git rev-parse --short=10 HEAD WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
                    OUTPUT_VARIABLE VIGIL_BUILD_COMMIT OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
endif()
if(NOT VIGIL_BUILD_COMMIT)
    set(VIGIL_BUILD_COMMIT "local")
endif()
string(TIMESTAMP VIGIL_BUILD_TIME "%Y%m%d%H%M%S" UTC)
set(VIGIL_BUILD_ID "${VIGIL_BUILD_COMMIT}.${VIGIL_BUILD_TIME}")

project(Vigil VERSION ${VIGIL_VERSION_MAJOR}.${VIGIL_VERSION_MINOR}.${VIGIL_VERSION_PATCH} LANGUAGES CXX RC)

option(VIGIL_BUILD_DLL "Build Vigil.dll and Vigil.exe (requires JNI headers from a JDK)" ON)
option(VIGIL_BUILD_PREVIEW "Build the standalone UI preview harness" ON)
option(VIGIL_BUILD_TESTS "Build the test suites and the validation tools" ON)
option(VIGIL_WARNINGS_AS_ERRORS "Treat compiler warnings as errors (CI)" OFF)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")

if(MSVC)
    add_compile_options($<$<COMPILE_LANGUAGE:CXX>:/W4> $<$<COMPILE_LANGUAGE:CXX>:/permissive->
                        $<$<COMPILE_LANGUAGE:CXX>:/utf-8> $<$<COMPILE_LANGUAGE:CXX>:/MP>
                        $<$<COMPILE_LANGUAGE:CXX>:/wd4100> $<$<COMPILE_LANGUAGE:CXX>:/wd4505>)
    if(VIGIL_WARNINGS_AS_ERRORS)
        add_compile_options($<$<COMPILE_LANGUAGE:CXX>:/WX>)
    endif()
    add_compile_definitions(NOMINMAX _CRT_SECURE_NO_WARNINGS)
endif()

set(VIGIL_GENERATED_DIR "${CMAKE_BINARY_DIR}/generated")
configure_file(src/core/version.h.in "${VIGIL_GENERATED_DIR}/core/version.h" @ONLY)
include_directories("${VIGIL_GENERATED_DIR}")

# ── Libraries ────────────────────────────────────────────────────────────────────────────────
# The split is a dependency rule, enforced by the linker (docs/ARCHITECTURE.md):
#   vigil_core       json, logging, paths, settings registry          (std + shell32 for paths)
#   vigil_detection  what the C++ host keeps of detection (RUST_PLAN.md P7D completion): the
#                    configuration types and documents (the Rust engine's declaration read back), the
#                    settings binding, the frame types the game adapter fills and the trace
#                    recorder: pure C++, depends only on vigil_core. The detection engine, the marks,
#                    profiles and history are Rust (rust/, linked below; RUST_PLAN.md P5, P7D)
#   vigil_services   the services' C++ side: the HTTPS transport, the identity façade (a view of the
#                    Rust identity service), the utilities' settings and activity log (depends on
#                    vigil_core). The services themselves are Rust (RUST_PLAN.md P7A, below)
# The interface and its toolkit are Rust (vigil-app, vigil-ui; RUST_PLAN.md P7C), and so is the launcher
# (rust/crates/vigil-launcher, Vigil.exe; P8). The C++ toolkit (src/ui, vigil_toolkit) and the C++
# launcher were removed at the P8 completion (P8_COMPLETION_PLAN.md).
# Nothing in vigil_detection may include JNI, OpenGL, WinHTTP or <windows.h>.
add_library(vigil_core STATIC
    src/core/json.cpp
    src/core/clock.cpp
    src/core/diagnostics.cpp
    src/core/file_events.cpp
    src/core/key_names.cpp
    src/core/log.cpp
    src/core/paths.cpp
    src/core/settings.cpp
)
# assets/: resources.h, the resource ids the .rc scripts and their readers share.
target_include_directories(vigil_core PUBLIC src assets "${VIGIL_GENERATED_DIR}")
target_link_libraries(vigil_core PUBLIC shell32 ole32 user32)

add_library(vigil_detection STATIC
    src/detection/config.cpp
    src/detection/config_binding.cpp
    src/detection/trace.cpp
)
target_link_libraries(vigil_detection PUBLIC vigil_core)

add_library(vigil_services STATIC
    src/net/http.cpp
    src/identity/identity.cpp
    src/utilities/utilities.cpp
)
target_link_libraries(vigil_services PUBLIC vigil_core winhttp)

# ── The engine: Rust, behind the engine host (RUST_PLAN.md P4, P5; P5_COMPLETION_PLAN.md) ─────
#   vigil_shadow       the engine host (host.*: the Rust engine, its configuration, log, restart
#                      and stop, the runtime's queries) and the Rust engine's C ABI wrapper, over
#                      vigil_rs.lib. Since the P7D completion no C++ copy of the engine's state exists
#                      (the view, its digests and dump were removed with the C++ engine model)
# VIGIL_RUST_ENGINE (on by default, needs cargo) builds vigil_rs.lib (rust/crates/vigil-ffi). Since
# the C++ engine was removed, everything that runs an engine needs it: Vigil.dll, the preview, the
# engine-level suites and the tools; since the C++ services were removed (P7A) the services suites
# too; since the C++ interface was removed (P7C-1) the interface's harnesses too. Without it only
# the launcher instruments' probe and test runtimes build (the toolkit fixtures' C++ side left at P8).
option(VIGIL_RUST_ENGINE "Build the Rust engine (vigil_rs.lib) and everything that runs it (needs cargo)" ON)
# RUST_PLAN.md P7D (P7D_PLAN.md §3.4): the runtime's decisions on the engine's query answers — the chat
# alert lines, the match briefing, the highlight style, the world-hook trigger, the /vigil <player>
# lookup — without JNI, so the offline harness runs the runtime's real code (VigilShadow --runtime).
add_library(vigil_runtime STATIC src/game/alerts.cpp src/game/chat_language.cpp)
target_link_libraries(vigil_runtime PUBLIC vigil_core)
set(VIGIL_CARGO_TARGET "${CMAKE_BINARY_DIR}/cargo")
if(VIGIL_BUILD_DLL AND NOT VIGIL_RUST_ENGINE)
    message(FATAL_ERROR "Vigil.dll runs the Rust engine: VIGIL_BUILD_DLL needs VIGIL_RUST_ENGINE (RUST_PLAN.md P5).")
endif()
if(VIGIL_BUILD_PREVIEW AND NOT VIGIL_RUST_ENGINE)
    message(FATAL_ERROR "The preview renders the Rust engine's state: VIGIL_BUILD_PREVIEW needs VIGIL_RUST_ENGINE.")
endif()
if(VIGIL_RUST_ENGINE)
    find_program(CARGO cargo HINTS "$ENV{USERPROFILE}/.cargo/bin" REQUIRED)
    # rust/.cargo/config.toml puts every Rust target on the static CRT the DLL uses (/MT). Without it
    # cargo silently builds against the dynamic CRT and the CRT fixtures prove the wrong runtime
    # (P5_PLAN.md §1.3 A2: the file was untracked after P4), so refuse instead.
    if(NOT EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/rust/.cargo/config.toml")
        message(FATAL_ERROR "rust/.cargo/config.toml is missing: VIGIL_RUST_ENGINE needs it (static CRT, RUST_PLAN.md §6.2). "
                            "It is part of the repository; restore it (git checkout -- rust/.cargo/config.toml).")
    endif()
    # Since P9 the one Rust library is vigil_runtime.lib (rust/crates/vigil-runtime): vigil-ffi's component
    # ABI (1-8), the JNI proxy and tape (vigil-jni) and the runtime (ABI 9). The CMake target keeps the
    # name vigil_rs (vigil_runtime is the C++ runtime's decisions library below).
    set(VIGIL_RS_LIB "${VIGIL_CARGO_TARGET}/release/vigil_runtime.lib")
    file(GLOB VIGIL_JAVA_CLASSES CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/java/classes/*.class")
    file(GLOB_RECURSE VIGIL_RS_SOURCES CONFIGURE_DEPENDS
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ffi/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-jni/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-runtime/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-detection/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-services/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-formats/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ui/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-app/src/*.rs")
    add_custom_command(OUTPUT "${VIGIL_RS_LIB}"
        # The version and build id the C++ side carries (core/version.h), for the Rust runtime's own
        # (vigil-runtime ui_host.rs VERSION, BUILD_ID): the header is regenerated with each new build id.
        COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET}
                "VIGIL_VERSION=${VIGIL_VERSION_STRING}" "VIGIL_BUILD_ID=${VIGIL_BUILD_ID}"
                "${CARGO}" build --release -p vigil-runtime --lib
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust"
        DEPENDS ${VIGIL_RS_SOURCES} "${VIGIL_GENERATED_DIR}/core/version.h"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.lock"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/.cargo/config.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/rust-toolchain.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ffi/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-jni/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-runtime/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-detection/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-services/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-services/src/nick_skins.inc"
                ${VIGIL_JAVA_CLASSES}
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-formats/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ui/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-app/Cargo.toml"
        COMMENT "cargo build -p vigil-runtime (vigil_runtime.lib, static CRT, panic = unwind)"
        VERBATIM)
    add_custom_target(vigil_rs_build DEPENDS "${VIGIL_RS_LIB}")
    add_library(vigil_rs STATIC IMPORTED GLOBAL)
    # What Rust's std needs (`cargo rustc -p vigil-runtime --crate-type staticlib -- --print
    # native-static-libs`; the static CRT, libcmt, is already the C++ default with /MT).
    set_target_properties(vigil_rs PROPERTIES IMPORTED_LOCATION "${VIGIL_RS_LIB}"
                          INTERFACE_LINK_LIBRARIES "kernel32;ntdll;userenv;ws2_32;dbghelp;opengl32;gdi32;user32;winmm;shell32;ole32;winhttp")
    add_library(vigil_shadow STATIC src/shadow/rust_engine.cpp src/shadow/host.cpp src/shadow/engine_queries.cpp
                src/shadow/rust_log.cpp src/shadow/file_taps.cpp)
    target_link_libraries(vigil_shadow PUBLIC vigil_detection vigil_rs)
    add_dependencies(vigil_shadow vigil_rs_build)
    # RUST_PLAN.md P7A (P7A_COMPLETION_PLAN.md §3): the utilities and identity tools are the Rust
    # services. The clients UtilitiesRuntime calls and the view's digests (services_script,
    # services_digest), the services' C ABI wrappers and the driver.
    add_library(vigil_services_driver STATIC
        src/shadow/services_digest.cpp
        src/shadow/services_script.cpp
        src/shadow/rust_services.cpp
        src/shadow/rust_identity.cpp
        src/shadow/services_driver.cpp
    )
    target_link_libraries(vigil_services_driver PUBLIC vigil_services vigil_shadow)
    # RUST_PLAN.md P7C (P7C_PLAN.md §2.4), P7C-1: the Rust interface behind the C ABI with its host
    # (rust_ui), its settings' declarations (ui_settings) and the driver that restarts it once if it
    # fails, then stops it (ui_driver). The only interface: no C++ fallback since P7C-1.
    add_library(vigil_ui_driver STATIC src/shadow/rust_ui.cpp src/shadow/ui_driver.cpp src/shadow/ui_settings.cpp)
    target_link_libraries(vigil_ui_driver PUBLIC vigil_shadow vigil_services_driver)
endif()

# ── Vigil.dll (runtime injected into the game) and Vigil.exe (the only file users run) ───────
if(VIGIL_BUILD_DLL)
    find_package(JNI REQUIRED)
    set(VIGIL_DLL_SOURCES
        src/platform/dllmain.cpp
        src/platform/hooks.cpp
        src/platform/runtime_guard.cpp
        src/game/chat.cpp
        src/game/class_finder.cpp
        src/game/context.cpp
        src/game/jvm.cpp
        src/game/mc.cpp
        src/game/minecraft_util.cpp
        src/game/runtime.cpp
        src/game/sampler.cpp
        src/game/utilities_runtime.cpp
        src/game/world_render.cpp)
    add_library(Vigil SHARED ${VIGIL_DLL_SOURCES} assets/vigil.rc)
    target_include_directories(Vigil PRIVATE ${JNI_INCLUDE_DIRS})
    target_link_libraries(Vigil PRIVATE vigil_runtime vigil_ui_driver vigil_shadow vigil_services_driver)
    # P9_PLAN.md §4.5 (V10): the C++ runtime's pure text helpers over a fixed corpus, built from the DLL's own
    # sources (tests/fixtures/runtime/text.txt; vigil-runtime-harness text gives the same outputs).
    add_executable(runtime_text tests/runtime/runtime_text.cpp ${VIGIL_DLL_SOURCES})
    target_include_directories(runtime_text PRIVATE ${JNI_INCLUDE_DIRS})
    target_link_libraries(runtime_text PRIVATE vigil_runtime vigil_ui_driver vigil_shadow vigil_services_driver)

    # Vigil.exe embeds Vigil.dll as a plain (uncompressed, unencrypted) resource and writes it to
    # a fixed, versioned path at run time. The embedding script is generated so it can name the
    # DLL's build location for any generator/configuration.
    set(VIGIL_EMBED_RC "${VIGIL_GENERATED_DIR}/launcher_embed_$<CONFIG>.rc")
    file(GENERATE OUTPUT "${VIGIL_EMBED_RC}"
         CONTENT "// Generated: Vigil.dll as resource 301 (VIGIL_RES_EMBEDDED_DLL in assets/resources.h).\n301 RCDATA \"$<TARGET_FILE:Vigil>\"\n")
    set_source_files_properties("${VIGIL_EMBED_RC}" PROPERTIES GENERATED TRUE OBJECT_DEPENDS "$<TARGET_FILE:Vigil>")

    # Vigil.exe is the Rust launcher (RUST_PLAN.md P8, P8_PLAN.md §3.2): rust/crates/vigil-launcher on
    # vigil-ui. CMake compiles its resources — assets/launcher.rc (icon, fonts, manifest, version
    # information) and the generated 301 RCDATA line — as an object library; cargo links the .res files
    # into the binary (build.rs, VIGIL_LAUNCHER_RES) with this build's version and build ID, under the
    # `launcher` profile (release settings, its own output folder: the workspace's --bins build never
    # overwrites it). The binary is copied next to Vigil.dll as Vigil.exe; every script that names
    # build/<config>/Vigil.exe is unchanged. The Rust harness (vigil-launcher-harness) is built by the
    # same command, with the same version and build, for the launcher instruments.
    add_library(vigil_launcher_res OBJECT assets/launcher.rc "${VIGIL_EMBED_RC}")
    target_include_directories(vigil_launcher_res PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/assets" "${VIGIL_GENERATED_DIR}")
    add_dependencies(vigil_launcher_res Vigil)
    file(GLOB_RECURSE VIGIL_LAUNCHER_SOURCES CONFIGURE_DEPENDS
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-launcher/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ui/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-formats/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-detection/src/*.rs")
    set(VIGIL_LAUNCHER_STAMP "${CMAKE_BINARY_DIR}/launcher/$<CONFIG>/vigil-launcher.stamp")
    add_custom_command(OUTPUT "${VIGIL_LAUNCHER_STAMP}"
        COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET}
                "VIGIL_VERSION=${VIGIL_VERSION_STRING}" "VIGIL_BUILD_ID=${VIGIL_BUILD_ID}"
                "VIGIL_LAUNCHER_RES=$<JOIN:$<TARGET_OBJECTS:vigil_launcher_res>,|>"
                "${CARGO}" build --profile launcher -p vigil-launcher --bins
        COMMAND "${CMAKE_COMMAND}" -E copy "${VIGIL_CARGO_TARGET}/launcher/vigil-launcher.exe" "$<TARGET_FILE_DIR:Vigil>/Vigil.exe"
        COMMAND "${CMAKE_COMMAND}" -E touch "${VIGIL_LAUNCHER_STAMP}"
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust"
        DEPENDS vigil_launcher_res $<TARGET_OBJECTS:vigil_launcher_res> ${VIGIL_LAUNCHER_SOURCES}
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.lock"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/.cargo/config.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/rust-toolchain.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-launcher/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ui/Cargo.toml"
        COMMENT "cargo build -p vigil-launcher (Vigil.exe, the Rust launcher; static CRT, panic = unwind)"
        VERBATIM)
    add_custom_target(VigilApp ALL DEPENDS "${VIGIL_LAUNCHER_STAMP}")
    add_dependencies(VigilApp vigil_launcher_res Vigil)
endif()

# ── Preview harness ──────────────────────────────────────────────────────────────────────────
if(VIGIL_BUILD_PREVIEW)
    # Its GL helpers are its own (preview_gl.*, since P8; the C++ toolkit is gone).
    add_executable(VigilPreview tools/preview/preview.cpp tools/preview/preview_gl.cpp assets/vigil.rc)
    target_link_libraries(VigilPreview PRIVATE vigil_ui_driver vigil_shadow vigil_services_driver opengl32)
    # P7D: the seed marks and saved profile it starts from (frozen; the preview has no C++ engine model).
    target_compile_definitions(VigilPreview PRIVATE VIGIL_PREVIEW_FIXTURE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/preview")
endif()

# ── Tests and the validation tools ───────────────────────────────────────────────────────────
if(VIGIL_BUILD_TESTS)
    enable_testing()
    # P7C-1: the C++ interface's suite (ui_logic) was removed with it; its tests are retired in the
    # test parity matrix (tests/test-parity.json) and their Rust twins run in vigil-app.

    # The UI fixtures (tests/fixtures/ui: CRT math, themes, highlight colors, motion, sounds) are frozen:
    # the C++ toolkit that wrote them (VigilUiFixtures) was removed at the P8 completion, after proving on
    # its last build (1.0-dev.31) that the committed files are exactly what it generated. The Rust side
    # checks them (vigil-ui tests/fixtures.rs, vigil-ffi tests/ui_abi.rs; CTest rust_tests, CI's cargo test).

    # RUST_PLAN.md P8: the launcher instruments' C++ side (P8_PLAN.md §2.1). VigilLauncherProbe is the game
    # as the launcher sees it, signalling with Vigil.dll's own handshake code (runtime_guard.cpp), and the
    # test runtimes are what the instruments inject instead of Vigil.dll (both stay until the DLL side
    # moves to Rust, P10). The C++ launcher's harness left with the C++ launcher at the P8 completion.
    add_executable(VigilLauncherProbe tests/launcher/launcher_probe.cpp src/platform/runtime_guard.cpp)
    target_link_libraries(VigilLauncherProbe PRIVATE vigil_core)
    add_library(VigilTestRuntime SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime.rc)
    add_library(VigilTestRuntimeBare SHARED tests/launcher/test_runtime.cpp)
    add_library(VigilTestRuntimeOld SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime_old.rc)
    add_library(VigilTestRuntimeOtherBuild SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime_other_build.rc)
    foreach(t VigilTestRuntime VigilTestRuntimeBare VigilTestRuntimeOld VigilTestRuntimeOtherBuild)
        target_include_directories(${t} PRIVATE "${VIGIL_GENERATED_DIR}")
    endforeach()

    # Everything that runs the engine runs the Rust engine as Vigil.dll does, through the engine
    # host (src/shadow/host.h, RUST_PLAN.md P5): the host suites, the tools and the offline host
    # harness. Since the P7D completion the C++ model suites (detection, records, validation) are
    # retired (tests/test-parity.json): their Rust twins run in rust/crates/vigil-detection.
    if(VIGIL_RUST_ENGINE)
        # The C++ host code the model suites also tested (RUST_PLAN.md P7D completion): the settings
        # registry, the configuration documents and binding against the Rust declaration, traces.
        add_executable(host_tests tests/host_tests.cpp)
        target_link_libraries(host_tests PRIVATE vigil_shadow)
        target_compile_definitions(host_tests PRIVATE VIGIL_TRACE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/traces"
                                                      VIGIL_FIXTURE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures")
        add_test(NAME host COMMAND host_tests)

        # Full-state parity probe over the scenario corpus and generated scenarios (tests/corpus.h,
        # tests/generator.h): the Rust engine through the engine host, compared with the C++ engine's
        # frozen outputs (tests/fixtures/engine-reference).
        add_executable(VigilParity tools/parity/parity.cpp)
        target_link_libraries(VigilParity PRIVATE vigil_shadow)
        target_compile_definitions(VigilParity PRIVATE VIGIL_FIXTURE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures")

        # Format fixtures shared with the Rust side (P2_PLAN.md): canonical forms, generators, and a
        # check that the committed fixtures are exactly what this build produces (the model's
        # fixtures are frozen since the P7D completion: vigil-formats checks them).
        add_executable(VigilFormats tools/formats/formats.cpp)
        target_link_libraries(VigilFormats PRIVATE vigil_shadow)
        add_test(NAME format_fixtures COMMAND VigilFormats check "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/formats")

        # The engine host as the DLL builds it (P5_PLAN.md V3-V10, P5_COMPLETION_PLAN.md V3-V8).
        add_executable(shadow_tests tests/shadow_tests.cpp)
        target_link_libraries(shadow_tests PRIVATE vigil_shadow)
        target_compile_definitions(shadow_tests PRIVATE VIGIL_TRACE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/traces")
        add_test(NAME shadow COMMAND shadow_tests)
        add_executable(VigilShadow tools/shadow/shadow.cpp)
        target_link_libraries(VigilShadow PRIVATE vigil_shadow vigil_runtime)
        add_test(NAME shadow_mode COMMAND VigilShadow --all --count 1000 --work "${CMAKE_BINARY_DIR}/shadow-mode"
                 --trace "${CMAKE_CURRENT_SOURCE_DIR}/tests/traces/golden-arena.vtrace"
                 --expect "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/engine-reference/host-sessions.txt")
        # RUST_PLAN.md P7D: the runtime's data path — its real decision code (vigil_runtime) on the Rust
        # engine's queries, against the frozen outputs (P7D_PLAN.md §4 V2; since the P7D completion
        # the pre-switch code on the view is gone, and the frozen outputs are the reference).
        add_test(NAME shadow_runtime COMMAND VigilShadow --runtime --count 1000 --work "${CMAKE_BINARY_DIR}/shadow-runtime"
                 --trace "${CMAKE_CURRENT_SOURCE_DIR}/tests/traces/golden-arena.vtrace"
                 --runtime-expect "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/engine-reference/runtime-outputs.txt")

        # RUST_PLAN.md P9 (P9_PLAN.md D10, G8): the Rust log writer core/log forwards to in Vigil.dll writes
        # what the C++ writer wrote, and both honour VIGIL_DATA_DIR.
        add_executable(runtime_log tests/runtime/runtime_log.cpp)
        target_link_libraries(runtime_log PRIVATE vigil_shadow)
        add_test(NAME runtime_log COMMAND runtime_log "${CMAKE_BINARY_DIR}/runtime-log")

        # RUST_PLAN.md P9 (P9_PLAN.md §4.1): the JNI function table's layout against the JDK's jni.h (V1),
        # and the recording proxy's forwarding of every function Vigil uses into a checking fake (V2).
        # They need the JDK's jni.h (as Vigil.dll does); without a JDK they are not built.
        find_package(JNI)
        if(JNI_FOUND)
            add_executable(jni_layout tests/jni/jni_layout.cpp)
            target_include_directories(jni_layout PRIVATE ${JNI_INCLUDE_DIRS})
            target_link_libraries(jni_layout PRIVATE vigil_rs)
            add_dependencies(jni_layout vigil_rs_build)
            add_test(NAME jni_layout COMMAND jni_layout)
            add_executable(jni_forwarding tests/jni/jni_forwarding.cpp)
            target_include_directories(jni_forwarding PRIVATE ${JNI_INCLUDE_DIRS})
            target_link_libraries(jni_forwarding PRIVATE vigil_rs)
            add_dependencies(jni_forwarding vigil_rs_build)
            add_test(NAME jni_forwarding COMMAND jni_forwarding "${CMAKE_BINARY_DIR}/jni-forwarding")
            # P9_PLAN.md §4.4: the probe game's native host (test code): the LWJGL window, its GL context,
            # SwapBuffers and scripted input (tools/ci/runtime_parity.py probe).
            add_library(VigilProbeHost SHARED tests/probe-game/host/probe_host.cpp)
            target_include_directories(VigilProbeHost PRIVATE ${JNI_INCLUDE_DIRS})
            target_link_libraries(VigilProbeHost PRIVATE opengl32 gdi32 user32)
        else()
            message(STATUS "No JDK found: the JNI layout and forwarding tests (P9 V1, V2) are not built.")
        endif()

        # RUST_PLAN.md P7A: the utilities and identity tools as the DLL runs them — the Rust services
        # through the driver. The features suite (its C++ tests, on the product path since the C++
        # services were removed), the driver's tests, and the offline harness: the fixtures, and
        # 1 000 generated sessions through the clients, the driver and the threaded Rust service
        # against the C++ services' frozen results (P7A_COMPLETION_PLAN.md V3-V6).
        add_executable(feature_tests tests/feature_tests.cpp)
        target_link_libraries(feature_tests PRIVATE vigil_services_driver)
        target_compile_definitions(feature_tests PRIVATE VIGIL_FIXTURE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures")
        add_test(NAME features COMMAND feature_tests)
        add_executable(services_tests tests/services_tests.cpp)
        target_link_libraries(services_tests PRIVATE vigil_services_driver)
        add_test(NAME services COMMAND services_tests)
        add_executable(VigilServices tools/services/services.cpp)
        target_link_libraries(VigilServices PRIVATE vigil_services_driver)
        add_test(NAME services_mode COMMAND VigilServices --all --count 1000 --work "${CMAKE_BINARY_DIR}/services-mode"
                 --fixtures "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/services"
                 --reference "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/services-reference")

        # RUST_PLAN.md P8: the launcher instruments (tools/ci/launcher_parity.py, P8_PLAN.md §4). Vigil.exe
        # (the Rust launcher, which every build with the DLL makes) against the frozen references recorded
        # from the C++ launcher (tests/fixtures/launcher-reference): --version, the self-check on intact and
        # damaged copies, the window's frames at five scales (pixels at tolerance 0, on every renderer the
        # references hold), 44 flow scenarios against the probe game (steps, outcome, files, log,
        # shortcuts), the window score and the string catalog. Without framebuffer objects the frames are
        # skipped and the rest still runs. Not under VIGIL_BUILD_RUST: it needs only this build.
        if(VIGIL_BUILD_DLL)
            find_package(Python3 COMPONENTS Interpreter REQUIRED)
            add_test(NAME launcher_parity
                     COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/launcher_parity.py"
                             --build "$<TARGET_FILE_DIR:Vigil>" --rust-dir "${VIGIL_CARGO_TARGET}/launcher"
                             --scratch "${CMAKE_BINARY_DIR}/launcher-parity")
            set_tests_properties(launcher_parity PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 3600)
        endif()
    endif()
endif()

# ── Rust (optional): the workspace's tools and tests (RUST_PLAN.md §6.2) ─────────────────────
# With VIGIL_BUILD_RUST=ON, `cmake --build` builds the Rust tools and CTest runs the Rust tests, the
# cross-language format round trips, engine parity and test parity. (Linking the engine into
# Vigil.dll is VIGIL_RUST_ENGINE, above; both share the cargo target directory.)
option(VIGIL_BUILD_RUST "Build and test the Rust workspace in rust/ (needs cargo)" OFF)
if(VIGIL_BUILD_RUST AND VIGIL_BUILD_TESTS AND NOT VIGIL_RUST_ENGINE)
    message(FATAL_ERROR "VIGIL_BUILD_RUST compares the Rust tools with VigilFormats and VigilParity, which need VIGIL_RUST_ENGINE.")
endif()
if(VIGIL_BUILD_RUST AND VIGIL_BUILD_TESTS)
    find_program(CARGO cargo HINTS "$ENV{USERPROFILE}/.cargo/bin" REQUIRED)
    add_custom_target(vigil_rust ALL
        COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET} "${CARGO}" build --release --bins
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust"
        COMMENT "cargo build (rust/)"
        VERBATIM)
    add_test(NAME rust_tests
             COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET} "${CARGO}" test --release
             WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust")
    find_package(Python3 COMPONENTS Interpreter REQUIRED)
    add_test(NAME format_round_trips
             COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/cross_formats.py"
                     --cpp "$<TARGET_FILE:VigilFormats>" --rust "${VIGIL_CARGO_TARGET}/release/vigil-fmt.exe"
                     --fixtures "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures" --work "${CMAKE_BINARY_DIR}/format-round-trips")
    # The golden trace replays to its committed outcome through the Rust engine (VigilReplay's check
    # until the P7D completion removed it with the C++ engine model).
    add_test(NAME golden_outcome
             COMMAND "${VIGIL_CARGO_TARGET}/release/replay-check.exe" "${CMAKE_CURRENT_SOURCE_DIR}/tests/traces/golden-arena.vtrace"
                     "${CMAKE_CURRENT_SOURCE_DIR}/tests/traces/golden-arena.expect.json" --strict --engine)
    # P3A/P3B (since P5: against the C++ engine's frozen outputs): the Rust engine, natively and
    # through the engine host, against what the C++ engine produced — full state, persistence sinks
    # and marks scripts, byte for byte (docs/VALIDATION.md §9).
    add_test(NAME engine_parity
             COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/engine_parity.py"
                     --cpp "$<TARGET_FILE:VigilParity>" --rust "${VIGIL_CARGO_TARGET}/release/vigil-parity.exe"
                     --reference "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/engine-reference"
                     --work "${CMAKE_BINARY_DIR}/engine-parity" --count 1000)
    # P3B: every C++ engine test has a Rust counterpart of the same name, with the same expectations
    # and the same frames (tests/test-parity.json, docs/VALIDATION.md §10); the retired C++ tests
    # (since the P7D completion every engine-level suite) keep the record of their last run.
    add_test(NAME test_parity
             COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET}
                     "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/test_parity.py"
                     --cpp-dir "$<TARGET_FILE_DIR:feature_tests>" --rust-dir "${CMAKE_CURRENT_SOURCE_DIR}/rust" --cargo "${CARGO}")
    # P6, since the P7A completion against the C++ services' frozen results: the frozen sessions'
    # events through the native Rust services (vigil-services run) and through the ABI (VigilServices
    # --replay): every result line and every request identical (docs/VALIDATION.md §13).
    add_test(NAME services_parity
             COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/services_parity.py"
                     --cpp "$<TARGET_FILE:VigilServices>" --rust "${VIGIL_CARGO_TARGET}/release/vigil-services.exe"
                     --reference "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/services-reference"
                     --work "${CMAKE_BINARY_DIR}/services-parity")
    # The interface against its frozen references (P7C-1, P7C_COMPLETION_PLAN.md §4; the C++
    # interface and toolkit gallery they were frozen from were removed; docs/VALIDATION.md §14, §15).
    # toolkit_parity: every gallery scene × the 9 built-in themes × scales 1 and 1.5 through the Rust
    # toolkit (vigil-preview --gallery), raw RGBA digests against tests/fixtures/ui-reference/
    # gallery.json; page_parity: every page, tab, overlay and state × the 9 themes × scales 0.8, 1 and
    # 1.4 (VigilPreview --reference), frame digests and focus, navigation, label and search probes
    # against pages.json; ui_workflows: every mutating workflow's marks, settings, records and host
    # actions against workflows.json; ui_switch: the driver's failure handling (restart, stop,
    # unavailable) and B1; ui_declarations: every setting's declaration against
    # settings-declarations.txt. Frame digests are compared on the renderer they were recorded on
    # (others: probes and files only, and a note); they need OpenGL framebuffer objects: where the
    # only OpenGL is GDI's software 1.1 (hosted runners) the harnesses exit 77 and CTest reports the
    # tests skipped.
    if(VIGIL_BUILD_PREVIEW)
        add_test(NAME toolkit_parity
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/toolkit_parity.py"
                         --rust "${VIGIL_CARGO_TARGET}/release/vigil-preview.exe"
                         --scenes "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/ui/gallery"
                         --work "${CMAKE_BINARY_DIR}/toolkit-parity")
        add_test(NAME page_parity
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/page_parity.py"
                         --preview "$<TARGET_FILE:VigilPreview>" --work "${CMAKE_BINARY_DIR}/page-parity")
        add_test(NAME ui_workflows
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/ui_workflows.py"
                         --preview "$<TARGET_FILE:VigilPreview>" --work "${CMAKE_BINARY_DIR}/ui-workflows")
        add_test(NAME ui_switch
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/ui_switch.py"
                         --preview "$<TARGET_FILE:VigilPreview>" --work "${CMAKE_BINARY_DIR}/ui-switch")
        add_test(NAME ui_declarations
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/ui_declarations.py"
                         --preview "$<TARGET_FILE:VigilPreview>" --work "${CMAKE_BINARY_DIR}/ui-declarations")
        set_tests_properties(toolkit_parity page_parity ui_workflows ui_switch PROPERTIES SKIP_RETURN_CODE 77)
    endif()
    # P9_PLAN.md §4.5 (V10, V11): every session VigilShadow --primary and --runtime run (VigilShadow --plans:
    # the C++ generator stays their source) through the Rust runtime's engine host and its decisions
    # (vigil-runtime-harness host, runtime), against the frozen host-sessions.txt and runtime-outputs.txt.
    if(TARGET VigilShadow)
        add_test(NAME runtime_host_parity
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/host_parity.py"
                         --shadow "$<TARGET_FILE:VigilShadow>"
                         --harness "${VIGIL_CARGO_TARGET}/release/vigil-runtime-harness.exe"
                         --reference "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/engine-reference"
                         --trace "${CMAKE_CURRENT_SOURCE_DIR}/tests/traces/golden-arena.vtrace"
                         --work "${CMAKE_BINARY_DIR}/runtime-host-parity")
        set_tests_properties(runtime_host_parity PROPERTIES TIMEOUT 1800)
    endif()
    # P9_PLAN.md §4.5 (V11): the generated services sessions (VigilServices --plans) through the Rust runtime's
    # utility clients and services driver, against the C++ services' frozen results.
    if(TARGET VigilServices)
        add_test(NAME runtime_services_parity
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/host_parity.py" --mode services
                         --services "$<TARGET_FILE:VigilServices>"
                         --harness "${VIGIL_CARGO_TARGET}/release/vigil-runtime-harness.exe"
                         --reference "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/services-reference"
                         --work "${CMAKE_BINARY_DIR}/runtime-services-parity")
        set_tests_properties(runtime_services_parity PROPERTIES TIMEOUT 1800 PROCESSORS 8)
    endif()
    # P9_PLAN.md §4.5 (V11): the interface through the Rust runtime's own host and drivers (vigil-app-preview,
    # VigilPreview's twin): the four instruments above unchanged, and every page capture also beside
    # VigilPreview's, the same frame and probes on whatever renderer runs them.
    if(VIGIL_BUILD_PREVIEW)
        set(app_preview "${VIGIL_CARGO_TARGET}/release/vigil-app-preview.exe")
        add_test(NAME runtime_page_parity
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/page_parity.py"
                         --preview "${app_preview}" --against "$<TARGET_FILE:VigilPreview>"
                         --work "${CMAKE_BINARY_DIR}/runtime-page-parity")
        set_tests_properties(runtime_page_parity PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 3600 PROCESSORS 4)
        foreach(t ui_workflows ui_switch ui_declarations)
            add_test(NAME runtime_${t}
                     COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/${t}.py"
                             --preview "${app_preview}" --work "${CMAKE_BINARY_DIR}/runtime-${t}")
            set_tests_properties(runtime_${t} PROPERTIES SKIP_RETURN_CODE 77)
        endforeach()
    endif()
    # P9_PLAN.md §4.5 (V10, V12): the frozen runtime fixtures (tests/fixtures/runtime): the C++ recorder still
    # writes them, and the Rust runtime gives every output in them (the text helpers, the registry's scripts).
    if(TARGET runtime_text)
        add_test(NAME runtime_fixtures
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/runtime_fixtures.py"
                         --recorder "$<TARGET_FILE:runtime_text>"
                         --harness "${VIGIL_CARGO_TARGET}/release/vigil-runtime-harness.exe"
                         --fixtures "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/runtime"
                         --work "${CMAKE_BINARY_DIR}/runtime-fixtures")
        # V17, the part that stays on this machine: both HTTPS transports on URLs they refuse, a closed port and
        # local servers that hang up or never answer. The fetches from a real server need --network, by hand.
        add_test(NAME runtime_transport
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/transport_parity.py"
                         --cpp "$<TARGET_FILE:runtime_text>"
                         --rust "${VIGIL_CARGO_TARGET}/release/vigil-runtime-harness.exe")
    endif()
    # P9_PLAN.md §4.2 (V5): the C++ runtime's frozen tapes of the probe game, strictly replayed through the Rust
    # runtime. No JVM, window or C++ code: it stays when the C++ runtime leaves (P9_COMPLETION_PLAN.md §1.3).
    add_test(NAME runtime_reference
             COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/runtime_parity.py" replay
                     --harness "${VIGIL_CARGO_TARGET}/release/vigil-runtime-harness.exe"
                     --work "${CMAKE_BINARY_DIR}/runtime-reference")
    set_tests_properties(runtime_reference PROPERTIES TIMEOUT 900 PROCESSORS 4)
    # P9_PLAN.md §4.4: the probe game. The product Vigil.dll in a real JVM (-Xcheck:jni) over the Java
    # stand-ins, every script recorded to a runtime tape and the tape strictly replayed through the Rust
    # runtime (vigil-runtime-harness replay): runtime_probe with the C++ runtime driving (the oracle
    # tapes), runtime_probe_rust with the Rust runtime driving; the scripts' events must agree.
    # runtime_probe_plain: the C++ runtime with no recorder, the same events (V3). Without a
    # JDK or a GL window the runner exits 77 and CTest reports the tests skipped.
    if(VIGIL_BUILD_DLL AND TARGET VigilProbeHost)
        foreach(runtime cpp rust plain)
            set(name runtime_probe)
            if(NOT runtime STREQUAL "cpp")
                set(name runtime_probe_${runtime})
            endif()
            add_test(NAME ${name}
                     COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/runtime_parity.py" probe
                             --dll "$<TARGET_FILE:Vigil>" --host "$<TARGET_FILE:VigilProbeHost>"
                             --harness "${VIGIL_CARGO_TARGET}/release/vigil-runtime-harness.exe"
                             --work "${CMAKE_BINARY_DIR}/${name}" --runtime ${runtime})
            # Eight games at once, whose events follow Vigil's real-time timers: nothing else beside them.
            set_tests_properties(${name} PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 1800 RUN_SERIAL TRUE)
        endforeach()
        # The runtime's error handling: calls into Java fail all over the C++ runtime (exceptions and nulls,
        # chosen by a seed, vigil-jni/src/plant.rs), and each tape must replay strictly through the Rust one.
        add_test(NAME runtime_probe_jni
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/runtime_parity.py" probe
                         --dll "$<TARGET_FILE:Vigil>" --host "$<TARGET_FILE:VigilProbeHost>"
                         --harness "${VIGIL_CARGO_TARGET}/release/vigil-runtime-harness.exe"
                         --work "${CMAKE_BINARY_DIR}/runtime_probe_jni" --runtime cpp
                         --variant jni-1 --variant jni-2 --variant jni-3 --variant jni-4)
        set_tests_properties(runtime_probe_jni PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 1800 RUN_SERIAL TRUE)
        # §4.3 in the probe (V7): the C++ runtime drives with the live JNI shadow on and no tape; the
        # events are the C++ runtime's and the shadow ends without a difference, a stop or a suspension.
        add_test(NAME runtime_probe_shadow
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/runtime_parity.py" shadow
                         --dll "$<TARGET_FILE:Vigil>" --host "$<TARGET_FILE:VigilProbeHost>"
                         --work "${CMAKE_BINARY_DIR}/runtime_probe_shadow")
        # Its cost budget is measured: alone.
        set_tests_properties(runtime_probe_shadow PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 3600 RUN_SERIAL TRUE)
        # D11 (V14): a panic planted in each runtime entry restarts the Rust runtime once and stops it at the
        # second; the game runs to its end and gets every window message; the shadow's own failures stop it alone;
        # when it cannot start or initialize, the C++ runtime takes over.
        add_test(NAME runtime_failure
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/runtime_parity.py" failure
                         --dll "$<TARGET_FILE:Vigil>" --host "$<TARGET_FILE:VigilProbeHost>"
                         --work "${CMAKE_BINARY_DIR}/runtime_failure")
        set_tests_properties(runtime_failure PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 900 RUN_SERIAL TRUE)
        # V15: the bedwars frame and world-pass cost, Rust at most 1.10 x C++ (best of 5); Vigil.dll's size,
        # imports and exports reported.
        add_test(NAME runtime_perf
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/runtime_parity.py" perf
                         --dll "$<TARGET_FILE:Vigil>" --host "$<TARGET_FILE:VigilProbeHost>"
                         --work "${CMAKE_BINARY_DIR}/runtime_perf")
        set_tests_properties(runtime_perf PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 900 RUN_SERIAL TRUE)
        # V13: the world pass's GL drawing into a framebuffer object, the Rust runtime against C++ in the
        # same run (pixels and GL state), and against tests/fixtures/runtime/highlight-gl.txt on its renderer.
        add_test(NAME runtime_probe_gl
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/runtime_parity.py" gl
                         --dll "$<TARGET_FILE:Vigil>" --host "$<TARGET_FILE:VigilProbeHost>"
                         --work "${CMAKE_BINARY_DIR}/runtime_probe_gl")
        set_tests_properties(runtime_probe_gl PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 600)
    endif()
endif()
