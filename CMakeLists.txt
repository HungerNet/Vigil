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
option(VIGIL_BUILD_TESTS "Build the test suites and the trace replay tool" ON)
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
#   vigil_detection  the engine model and declaration the UI reads, the marks store, profiles,
#                    traces and outcomes: pure C++, depends only on vigil_core. The detection
#                    engine itself is Rust (rust/, linked below; RUST_PLAN.md P5)
#   vigil_services   the services' C++ side: the HTTPS transport, the identity façade (a view of the
#                    Rust identity service), the utilities' settings and activity log (depends on
#                    vigil_core). The services themselves are Rust (RUST_PLAN.md P7A, below)
#   vigil_toolkit    the C++ drawing toolkit the launcher (Vigil.exe) draws with: OpenGL renderer,
#                    GDI typography, icons, themes, motion (std + OpenGL/GDI/user32). Not linked into
#                    Vigil.dll: the interface is Rust (RUST_PLAN.md P7C-1; the toolkit goes in P8)
# Nothing in vigil_detection may include JNI, OpenGL, WinHTTP or <windows.h>.
add_library(vigil_core STATIC
    src/core/json.cpp
    src/core/key_names.cpp
    src/core/log.cpp
    src/core/paths.cpp
    src/core/settings.cpp
)
target_include_directories(vigil_core PUBLIC src "${VIGIL_GENERATED_DIR}")
target_link_libraries(vigil_core PUBLIC shell32 ole32 user32)

add_library(vigil_detection STATIC
    src/detection/check.cpp
    src/detection/config.cpp
    src/detection/config_binding.cpp
    src/detection/engine.cpp
    src/detection/evidence.cpp
    src/detection/marks.cpp
    src/detection/match.cpp
    src/detection/roster.cpp
    src/detection/replay.cpp
    src/detection/session.cpp
    src/detection/snapshot.cpp
    src/detection/trace.cpp
    src/detection/checks/autoblock.cpp
    src/detection/checks/autoclicker.cpp
    src/detection/checks/bhop.cpp
    src/detection/checks/killaura.cpp
    src/detection/checks/noslow.cpp
    src/detection/checks/reach.cpp
    src/detection/checks/registry.cpp
    src/detection/checks/scaffold.cpp
    src/detection/checks/speed.cpp
    src/detection/checks/velocity.cpp
)
target_link_libraries(vigil_detection PUBLIC vigil_core)

add_library(vigil_services STATIC
    src/net/http.cpp
    src/identity/identity.cpp
    src/utilities/utilities.cpp
)
target_link_libraries(vigil_services PUBLIC vigil_core winhttp)

# ── The launcher's drawing toolkit (OpenGL fixed function + GDI typography) ──────────────────
# RUST_PLAN.md P7C-1 (P7C_COMPLETION_PLAN.md §3.1): the C++ interface (app, pages, HUD, widgets,
# records, search, suspicion, sounds) was removed; the interface is Rust (vigil-app over vigil-ui,
# in vigil_rs.lib). What remains is what Vigil.exe's window draws with, until P8 moves the launcher.
add_library(vigil_toolkit STATIC
    src/ui/anim.cpp
    src/ui/font.cpp
    src/ui/gfx.cpp
    src/ui/icons.cpp
    src/ui/theme.cpp
)
target_include_directories(vigil_toolkit PUBLIC src)
target_link_libraries(vigil_toolkit PUBLIC opengl32 gdi32 user32)

# ── The engine: Rust, behind the engine host (RUST_PLAN.md P4, P5; P5_COMPLETION_PLAN.md) ─────
#   vigil_shadow_core  the shadow digests, the full-state dump and the view of the Rust engine
#                      (pure C++ over the engine model)
#   vigil_shadow       the engine host (host.*: the Rust engine, the view and its checks, restart
#                      and stop) and the Rust engine's C ABI wrapper, over vigil_rs.lib
# VIGIL_RUST_ENGINE (on by default, needs cargo) builds vigil_rs.lib (rust/crates/vigil-ffi). Since
# the C++ engine was removed, everything that runs an engine needs it: Vigil.dll, the preview, the
# engine-level suites and the tools; since the C++ services were removed (P7A) the services suites
# too; since the C++ interface was removed (P7C-1) the interface's harnesses too. Without it only
# the toolkit fixtures build.
option(VIGIL_RUST_ENGINE "Build the Rust engine (vigil_rs.lib) and everything that runs it (needs cargo)" ON)
add_library(vigil_shadow_core STATIC
    src/shadow/digest.cpp
    src/shadow/dump.cpp
    src/shadow/view.cpp
    src/shadow/view_reference.cpp   # P7D: the runtime's queries answered by the view (the checked reference)
    src/shadow/engine_queries.cpp   # P7D: the query records (kept at the completion)
)
target_link_libraries(vigil_shadow_core PUBLIC vigil_detection)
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
    set(VIGIL_RS_LIB "${VIGIL_CARGO_TARGET}/release/vigil_rs.lib")
    file(GLOB_RECURSE VIGIL_RS_SOURCES CONFIGURE_DEPENDS
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ffi/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-detection/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-services/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-formats/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ui/src/*.rs"
         "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-app/src/*.rs")
    add_custom_command(OUTPUT "${VIGIL_RS_LIB}"
        COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET} "${CARGO}" build --release -p vigil-ffi --lib
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust"
        DEPENDS ${VIGIL_RS_SOURCES}
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.lock"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/.cargo/config.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/rust-toolchain.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ffi/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-detection/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-services/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/src/identity/nick_skins.inc"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-formats/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-ui/Cargo.toml"
                "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-app/Cargo.toml"
        COMMENT "cargo build -p vigil-ffi (vigil_rs.lib, static CRT, panic = unwind)"
        VERBATIM)
    add_custom_target(vigil_rs_build DEPENDS "${VIGIL_RS_LIB}")
    add_library(vigil_rs STATIC IMPORTED GLOBAL)
    # What Rust's std needs (`cargo rustc -p vigil-ffi --crate-type staticlib -- --print
    # native-static-libs`; the static CRT, libcmt, is already the C++ default with /MT).
    set_target_properties(vigil_rs PROPERTIES IMPORTED_LOCATION "${VIGIL_RS_LIB}"
                          INTERFACE_LINK_LIBRARIES "kernel32;ntdll;userenv;ws2_32;dbghelp;opengl32;gdi32;user32;winmm;shell32")
    add_library(vigil_shadow STATIC src/shadow/rust_engine.cpp src/shadow/host.cpp)
    target_link_libraries(vigil_shadow PUBLIC vigil_shadow_core vigil_rs)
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
    add_library(Vigil SHARED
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
        src/game/world_render.cpp
        assets/vigil.rc
    )
    target_include_directories(Vigil PRIVATE ${JNI_INCLUDE_DIRS})
    target_link_libraries(Vigil PRIVATE vigil_runtime vigil_ui_driver vigil_shadow vigil_services_driver bcrypt version)

    # Vigil.exe embeds Vigil.dll as a plain (uncompressed, unencrypted) resource and writes it to
    # a fixed, versioned path at run time. The embedding script is generated so it can name the
    # DLL's build location for any generator/configuration.
    set(VIGIL_EMBED_RC "${VIGIL_GENERATED_DIR}/launcher_embed_$<CONFIG>.rc")
    file(GENERATE OUTPUT "${VIGIL_EMBED_RC}"
         CONTENT "// Generated: Vigil.dll as resource 301 (VIGIL_RES_EMBEDDED_DLL in src/ui/resources.h).\n301 RCDATA \"$<TARGET_FILE:Vigil>\"\n")
    add_executable(VigilApp WIN32 src/platform/launcher.cpp src/platform/runtime_guard.cpp assets/launcher.rc "${VIGIL_EMBED_RC}")
    set_target_properties(VigilApp PROPERTIES OUTPUT_NAME Vigil)
    target_link_libraries(VigilApp PRIVATE vigil_toolkit vigil_core dwmapi bcrypt version)
    target_include_directories(VigilApp PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/src")
    add_dependencies(VigilApp Vigil)
    set_source_files_properties("${VIGIL_EMBED_RC}" PROPERTIES GENERATED TRUE OBJECT_DEPENDS "$<TARGET_FILE:Vigil>")
    if(MSVC)
        target_link_options(VigilApp PRIVATE /MANIFEST:NO)
    endif()
endif()

# ── Preview harness ──────────────────────────────────────────────────────────────────────────
if(VIGIL_BUILD_PREVIEW)
    add_executable(VigilPreview tools/preview/preview.cpp assets/vigil.rc)
    target_link_libraries(VigilPreview PRIVATE vigil_toolkit vigil_ui_driver vigil_shadow vigil_services_driver)
    # P7D: the seed marks and saved profile it starts from (frozen; the preview has no C++ engine model).
    target_compile_definitions(VigilPreview PRIVATE VIGIL_PREVIEW_FIXTURE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/preview")
endif()

# ── Tests and the trace replay tool ──────────────────────────────────────────────────────────
if(VIGIL_BUILD_TESTS)
    enable_testing()
    # P7C-1: the C++ interface's suite (ui_logic) was removed with it; its tests are retired in the
    # test parity matrix (tests/test-parity.json) and their Rust twins run in vigil-app.

    # P7B: the C++ toolkit's side of the UI fixtures the Rust toolkit is checked against (CRT math,
    # themes, highlight colors, motion; P7B_PLAN.md V2, V4) — the committed files are what this build
    # produces (sounds.txt is frozen since P7C-1 removed the C++ sounds).
    add_executable(VigilUiFixtures tools/ui_fixtures/ui_fixtures.cpp)
    target_link_libraries(VigilUiFixtures PRIVATE vigil_toolkit)
    add_test(NAME ui_fixtures COMMAND VigilUiFixtures check "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/ui")

    # Everything that runs the engine runs the Rust engine as Vigil.dll does, through the engine
    # host (tests/engine_world.h, RUST_PLAN.md P5): the engine-level suites, the tools and the
    # offline host harness.
    if(VIGIL_RUST_ENGINE)
        add_executable(detection_tests tests/detection_tests.cpp)
        target_link_libraries(detection_tests PRIVATE vigil_shadow)
        add_test(NAME detection COMMAND detection_tests)

        add_executable(records_tests tests/records_tests.cpp)
        target_link_libraries(records_tests PRIVATE vigil_shadow)
        add_test(NAME records COMMAND records_tests)

        add_executable(validation_tests tests/validation_tests.cpp)
        target_link_libraries(validation_tests PRIVATE vigil_shadow)
        add_test(NAME validation COMMAND validation_tests)
        # Golden traces and format fixtures are read from the source tree (tests/traces, tests/fixtures).
        target_compile_definitions(validation_tests PRIVATE VIGIL_TRACE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/traces"
                                                            VIGIL_FIXTURE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures")

        add_executable(VigilReplay tools/replay/replay.cpp)
        target_link_libraries(VigilReplay PRIVATE vigil_shadow)

        # Full-state parity probe over the scenario corpus and generated scenarios (tests/corpus.h,
        # tests/generator.h), compared with the C++ engine's frozen outputs (tests/fixtures/engine-reference).
        add_executable(VigilParity tools/parity/parity.cpp)
        target_link_libraries(VigilParity PRIVATE vigil_shadow)

        # Format fixtures shared with the Rust side (P2_PLAN.md): canonical forms, generators, and a
        # check that the committed fixtures are exactly what this build produces.
        add_executable(VigilFormats tools/formats/formats.cpp)
        target_link_libraries(VigilFormats PRIVATE vigil_shadow)
        add_test(NAME format_fixtures COMMAND VigilFormats check "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/formats")

        # The engine host as the DLL builds it (P5_PLAN.md V3-V10, P5_COMPLETION_PLAN.md V3-V8).
        add_executable(shadow_tests tests/shadow_tests.cpp)
        target_link_libraries(shadow_tests PRIVATE vigil_shadow)
        target_compile_definitions(shadow_tests PRIVATE VIGIL_TRACE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/tests/traces")
        add_test(NAME shadow COMMAND shadow_tests)
        add_executable(VigilShadow tools/shadow/shadow.cpp tools/shadow/runtime_reference.cpp)
        target_link_libraries(VigilShadow PRIVATE vigil_shadow vigil_runtime)
        add_test(NAME shadow_mode COMMAND VigilShadow --all --count 1000 --work "${CMAKE_BINARY_DIR}/shadow-mode"
                 --trace "${CMAKE_CURRENT_SOURCE_DIR}/tests/traces/golden-arena.vtrace"
                 --expect "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/engine-reference/host-sessions.txt")
        # RUST_PLAN.md P7D: the runtime's data path — its real decision code (vigil_runtime) on the Rust
        # engine's queries, against the pre-switch code on the view and the frozen outputs
        # (P7D_PLAN.md §4 V2).
        add_test(NAME shadow_runtime COMMAND VigilShadow --runtime --count 1000 --work "${CMAKE_BINARY_DIR}/shadow-runtime"
                 --trace "${CMAKE_CURRENT_SOURCE_DIR}/tests/traces/golden-arena.vtrace"
                 --runtime-expect "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/engine-reference/runtime-outputs.txt")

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
    # P3A/P3B (since P5: against the C++ engine's frozen outputs): the Rust engine, natively and
    # through the engine host, against what the C++ engine produced — full state, persistence sinks
    # and marks scripts, byte for byte (docs/VALIDATION.md §9).
    add_test(NAME engine_parity
             COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/engine_parity.py"
                     --cpp "$<TARGET_FILE:VigilParity>" --rust "${VIGIL_CARGO_TARGET}/release/vigil-parity.exe"
                     --reference "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures/engine-reference"
                     --work "${CMAKE_BINARY_DIR}/engine-parity" --count 1000)
    # P3B: every C++ engine test has a Rust counterpart of the same name, with the same expectations
    # and the same frames (tests/test-parity.json, docs/VALIDATION.md §10); the C++ suites now drive
    # the Rust engine through the engine host, and the three retired tests keep their record.
    add_test(NAME test_parity
             COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET}
                     "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/test_parity.py"
                     --cpp-dir "$<TARGET_FILE_DIR:detection_tests>" --rust-dir "${CMAKE_CURRENT_SOURCE_DIR}/rust" --cargo "${CARGO}")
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
endif()
