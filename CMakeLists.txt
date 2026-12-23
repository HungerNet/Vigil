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

option(VIGIL_BUILD_DLL "Build Vigil.dll and Vigil.exe" ON)
option(VIGIL_BUILD_TESTS "Build the C++ test programs and register the tests" ON)
option(VIGIL_BUILD_RUST "Build the Rust workspace's tools and register its tests and the parity instruments" OFF)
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
configure_file(src/platform/version.h.in "${VIGIL_GENERATED_DIR}/core/version.h" @ONLY)
include_directories("${VIGIL_GENERATED_DIR}")

# ── vigil_runtime.lib: the game runtime, all of it Rust (rust/crates/vigil-runtime) ───────────
# Cargo builds it with the detection engine, the services, the interface and the JNI layer inside. The C++
# code is the platform around it (src/platform; RUST_PLAN.md P10) and test hosts (docs/ARCHITECTURE.md).
find_program(CARGO cargo HINTS "$ENV{USERPROFILE}/.cargo/bin" REQUIRED)
# rust/.cargo/config.toml puts every Rust target on the static CRT the DLL uses (/MT). Without it cargo
# silently builds against the dynamic CRT, and the CRT fixtures prove the wrong runtime library.
if(NOT EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/rust/.cargo/config.toml")
    message(FATAL_ERROR "rust/.cargo/config.toml is missing (static CRT, RUST_PLAN.md §6.2). "
                        "It is part of the repository; restore it (git checkout -- rust/.cargo/config.toml).")
endif()
set(VIGIL_CARGO_TARGET "${CMAKE_BINARY_DIR}/cargo")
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

# ── Vigil.dll (runtime injected into the game) and Vigil.exe (the only file users run) ───────
if(VIGIL_BUILD_DLL)
    # The C++ platform (the claim, the window search, the hooks; RUST_PLAN.md P10) around the Rust runtime.
    add_library(Vigil SHARED src/platform/dllmain.cpp src/platform/hooks.cpp src/platform/runtime_guard.cpp assets/vigil.rc)
    target_link_libraries(Vigil PRIVATE vigil_rs)
    add_dependencies(Vigil vigil_rs_build)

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

# ── Tests ────────────────────────────────────────────────────────────────────────────────────
if(VIGIL_BUILD_TESTS)
    enable_testing()
    find_package(Python3 COMPONENTS Interpreter REQUIRED)

    # RUST_PLAN.md P8: the launcher instruments' test programs (P8_PLAN.md §2.1). VigilLauncherProbe is the game
    # as the launcher sees it, signalling with Vigil.dll's own handshake code (runtime_guard.cpp), and the
    # test runtimes are what the instruments inject instead of Vigil.dll (both stay until the DLL side
    # moves to Rust, P10).
    add_executable(VigilLauncherProbe tests/launcher/launcher_probe.cpp src/platform/runtime_guard.cpp)
    target_link_libraries(VigilLauncherProbe PRIVATE shell32 ole32 user32)
    add_library(VigilTestRuntime SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime.rc)
    add_library(VigilTestRuntimeBare SHARED tests/launcher/test_runtime.cpp)
    add_library(VigilTestRuntimeOld SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime_old.rc)
    add_library(VigilTestRuntimeOtherBuild SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime_other_build.rc)
    foreach(t VigilTestRuntime VigilTestRuntimeBare VigilTestRuntimeOld VigilTestRuntimeOtherBuild)
        target_include_directories(${t} PRIVATE "${VIGIL_GENERATED_DIR}")
    endforeach()

    # RUST_PLAN.md P10 (P10_PLAN.md §4, I1): the input hook (src/platform/hooks.cpp, compiled into the test) on
    # real windows: other tools on top of it, new windows, a game that is busy. Every message reaches Vigil and
    # the game once.
    add_executable(VigilHookScenarios tests/platform/hook_scenarios.cpp)
    target_link_libraries(VigilHookScenarios PRIVATE user32 gdi32 opengl32)
    add_test(NAME platform_hooks COMMAND VigilHookScenarios)
    set_tests_properties(platform_hooks PROPERTIES TIMEOUT 120)

    # RUST_PLAN.md P8: the launcher instruments (tools/ci/launcher_parity.py, P8_PLAN.md §4). Vigil.exe
    # (the Rust launcher, which every build with the DLL makes) against the frozen references recorded
    # from the C++ launcher (tests/fixtures/launcher-reference): --version, the self-check on intact and
    # damaged copies, the window's frames at five scales (pixels at tolerance 0, on every renderer the
    # references hold), 44 flow scenarios against the probe game (steps, outcome, files, log,
    # shortcuts), the window score and the string catalog. Without framebuffer objects the frames are
    # skipped and the rest still runs. Not under VIGIL_BUILD_RUST: it needs only this build.
    if(VIGIL_BUILD_DLL)
        add_test(NAME launcher_parity
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/launcher_parity.py"
                         --build "$<TARGET_FILE_DIR:Vigil>" --rust-dir "${VIGIL_CARGO_TARGET}/launcher"
                         --scratch "${CMAKE_BINARY_DIR}/launcher-parity")
        set_tests_properties(launcher_parity PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 3600)
    endif()

    # RUST_PLAN.md P9 (P9_PLAN.md §4.1): the JNI function table's layout against the JDK's jni.h (V1),
    # and the recording proxy's forwarding of every function Vigil uses into a checking fake (V2).
    # They need the JDK's jni.h; without a JDK they are not built.
    find_package(JNI)
    if(JNI_FOUND)
        # vigil-jni as a library of its own, with the functions only these tests call.
        set(VIGIL_JNI_TEST_LIB "${VIGIL_CARGO_TARGET}/release/vigil_jni.lib")
        file(GLOB_RECURSE VIGIL_JNI_SOURCES CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-jni/*.rs")
        add_custom_command(OUTPUT "${VIGIL_JNI_TEST_LIB}"
            COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET}
                    "${CARGO}" rustc --release -p vigil-jni --lib --features cpp-tests --crate-type staticlib
            WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust"
            DEPENDS ${VIGIL_JNI_SOURCES} "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-jni/Cargo.toml"
                    "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/.cargo/config.toml"
                    "${CMAKE_CURRENT_SOURCE_DIR}/rust/rust-toolchain.toml"
            COMMENT "cargo rustc -p vigil-jni (vigil_jni.lib, for the JNI tests)"
            VERBATIM)
        add_custom_target(vigil_jni_test_lib DEPENDS "${VIGIL_JNI_TEST_LIB}")
        foreach(t jni_layout jni_forwarding)
            add_executable(${t} tests/jni/${t}.cpp)
            target_include_directories(${t} PRIVATE ${JNI_INCLUDE_DIRS})
            target_link_libraries(${t} PRIVATE "${VIGIL_JNI_TEST_LIB}" kernel32 ntdll userenv ws2_32 dbghelp)
            add_dependencies(${t} vigil_jni_test_lib)
        endforeach()
        add_test(NAME jni_layout COMMAND jni_layout)
        add_test(NAME jni_forwarding COMMAND jni_forwarding "${CMAKE_BINARY_DIR}/jni-forwarding")
        # P9_PLAN.md §4.4: the probe game's native host (test code): the LWJGL window, its GL context,
        # SwapBuffers and scripted input (tools/ci/runtime_parity.py probe).
        add_library(VigilProbeHost SHARED tests/probe-game/host/probe_host.cpp)
        target_include_directories(VigilProbeHost PRIVATE ${JNI_INCLUDE_DIRS})
        target_link_libraries(VigilProbeHost PRIVATE opengl32 gdi32 user32)
    else()
        message(STATUS "No JDK found: the JNI layout and forwarding tests (P9 V1, V2) are not built.")
    endif()
endif()

# ── The Rust workspace's tools and tests, and the parity instruments (docs/VALIDATION.md) ─────
# Every instrument compares with a frozen reference: what the C++ code did on the same input before it was
# removed. vigil-testgen writes the generated inputs.
if(VIGIL_BUILD_RUST AND VIGIL_BUILD_TESTS)
    add_custom_target(vigil_rust ALL
        COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET} "${CARGO}" build --release --bins
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust"
        COMMENT "cargo build (rust/)"
        VERBATIM)
    set(tools "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci")
    set(fixtures "${CMAKE_CURRENT_SOURCE_DIR}/tests/fixtures")
    set(trace "${CMAKE_CURRENT_SOURCE_DIR}/tests/traces/golden-arena")
    set(bin "${VIGIL_CARGO_TARGET}/release")
    set(harness "${bin}/vigil-runtime-harness.exe")

    add_test(NAME rust_tests
             COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET} "${CARGO}" test --release
             WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust")
    # Every removed C++ test has the Rust test, or the instrument, that stands for it (tests/test-parity.json,
    # docs/VALIDATION.md §10).
    add_test(NAME test_parity
             COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET}
                     "${Python3_EXECUTABLE}" "${tools}/test_parity.py" --rust-dir "${CMAKE_CURRENT_SOURCE_DIR}/rust" --cargo "${CARGO}")
    # The golden trace replays to its committed outcome.
    add_test(NAME golden_outcome COMMAND "${bin}/replay-check.exe" "${trace}.vtrace" "${trace}.expect.json" --strict --engine)
    # The engine alone: full state, persistence sinks and marks scripts, byte for byte (§9).
    add_test(NAME engine_parity
             COMMAND "${Python3_EXECUTABLE}" "${tools}/engine_parity.py" --testgen "${bin}/vigil-testgen.exe"
                     --rust "${bin}/vigil-parity.exe" --reference "${fixtures}/engine-reference"
                     --work "${CMAKE_BINARY_DIR}/engine-parity")
    # The services alone: every event, result and request of the frozen sessions (§13).
    add_test(NAME services_parity
             COMMAND "${Python3_EXECUTABLE}" "${tools}/services_parity.py" --rust "${bin}/vigil-services.exe"
                     --reference "${fixtures}/services-reference" --work "${CMAKE_BINARY_DIR}/services-parity")
    # P9_PLAN.md §4.5 (V10, V11): the runtime's engine host, its decisions, and its utility clients and services
    # driver on the generated sessions.
    add_test(NAME runtime_host_parity
             COMMAND "${Python3_EXECUTABLE}" "${tools}/host_parity.py" --testgen "${bin}/vigil-testgen.exe" --harness "${harness}"
                     --reference "${fixtures}/engine-reference" --trace "${trace}.vtrace"
                     --work "${CMAKE_BINARY_DIR}/runtime-host-parity")
    set_tests_properties(runtime_host_parity PROPERTIES TIMEOUT 1800)
    add_test(NAME runtime_services_parity
             COMMAND "${Python3_EXECUTABLE}" "${tools}/host_parity.py" --mode services --testgen "${bin}/vigil-testgen.exe"
                     --harness "${harness}" --reference "${fixtures}/services-reference"
                     --work "${CMAKE_BINARY_DIR}/runtime-services-parity")
    set_tests_properties(runtime_services_parity PROPERTIES TIMEOUT 1800 PROCESSORS 8)
    # V10, V12: the text helpers, the registry's scripts and the log; V17's offline part: the HTTPS transport on URLs
    # it refuses, a closed port and local servers that hang up or never answer (--network, by hand, fetches).
    add_test(NAME runtime_fixtures
             COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_fixtures.py" --harness "${harness}"
                     --fixtures "${fixtures}/runtime" --work "${CMAKE_BINARY_DIR}/runtime-fixtures")
    add_test(NAME runtime_transport COMMAND "${Python3_EXECUTABLE}" "${tools}/transport_parity.py" --rust "${harness}")

    # The interface against its frozen references (§14, §15). toolkit_parity: every gallery scene x the 9
    # built-in themes x scales 1 and 1.5 through the toolkit. Through the runtime's own host and drivers
    # (vigil-app-preview): every page, tab, overlay and state x the 9 themes x scales 0.8, 1 and 1.4, frame
    # digests and focus, navigation, label and search probes; every mutating workflow; the driver's failure
    # handling; every setting's declaration. Frame digests are compared on the renderers they were recorded on
    # (others: probes and files only, and a note). Without OpenGL framebuffer objects (hosted runners) the
    # instruments exit 77 and CTest reports them skipped.
    add_test(NAME toolkit_parity
             COMMAND "${Python3_EXECUTABLE}" "${tools}/toolkit_parity.py" --rust "${bin}/vigil-preview.exe"
                     --scenes "${fixtures}/ui/gallery" --work "${CMAKE_BINARY_DIR}/toolkit-parity")
    set_tests_properties(toolkit_parity PROPERTIES SKIP_RETURN_CODE 77)
    foreach(t page_parity ui_workflows ui_switch ui_declarations)
        add_test(NAME runtime_${t}
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/${t}.py" --preview "${bin}/vigil-app-preview.exe"
                         --work "${CMAKE_BINARY_DIR}/runtime-${t}")
        set_tests_properties(runtime_${t} PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 3600)
    endforeach()
    set_tests_properties(runtime_page_parity PROPERTIES PROCESSORS 4)

    # P9_PLAN.md §4.2 (V5): the C++ runtime's tapes of the probe game, strictly replayed.
    add_test(NAME runtime_reference
             COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" replay --harness "${harness}"
                     --work "${CMAKE_BINARY_DIR}/runtime-reference")
    set_tests_properties(runtime_reference PROPERTIES TIMEOUT 900 PROCESSORS 4)
    # P9_PLAN.md §4.4: the probe game, the product Vigil.dll in a real JVM (-Xcheck:jni) over the Java stand-ins.
    #   runtime_probe      every script: what reaches the game, as with the C++ runtime (V3), and the tape replays (V4)
    #   runtime_probe_jni  the runtime's error handling: calls into Java fail all over it (exceptions and nulls,
    #                      chosen by a seed, vigil-jni/src/plant.rs), and each tape replays
    #   runtime_failure    D11 (V14): a panic planted in each entry restarts the runtime once and stops it at the
    #                      second; the game runs to its end. A failing start is refused and leaves the game alone
    #   runtime_perf       V15: the frame's and the world pass's cost, at most 1.10 x the C++ runtime's, frozen by machine
    #   runtime_probe_gl   V13: the world pass's pixels and GL state, on the renderer they were recorded on
    # Without a JDK or a GL window they exit 77 and CTest reports them skipped. Up to eight games run at once and
    # their events follow Vigil's real-time timers, or cost is measured: nothing else beside them.
    if(VIGIL_BUILD_DLL AND TARGET VigilProbeHost)
        set(game --dll "$<TARGET_FILE:Vigil>" --host "$<TARGET_FILE:VigilProbeHost>")
        add_test(NAME runtime_probe
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" probe ${game} --harness "${harness}"
                         --work "${CMAKE_BINARY_DIR}/runtime_probe")
        add_test(NAME runtime_probe_jni
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" probe ${game} --harness "${harness}"
                         --work "${CMAKE_BINARY_DIR}/runtime_probe_jni"
                         --variant jni-1 --variant jni-2 --variant jni-3 --variant jni-4)
        add_test(NAME runtime_failure
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" failure ${game} --work "${CMAKE_BINARY_DIR}/runtime_failure")
        add_test(NAME runtime_perf
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" perf ${game} --work "${CMAKE_BINARY_DIR}/runtime_perf")
        add_test(NAME runtime_probe_gl
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" gl ${game} --work "${CMAKE_BINARY_DIR}/runtime_probe_gl")
        set_tests_properties(runtime_probe runtime_probe_jni runtime_failure runtime_perf PROPERTIES
                             SKIP_RETURN_CODE 77 TIMEOUT 1800 RUN_SERIAL TRUE)
        set_tests_properties(runtime_probe_gl PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 600)
    endif()
endif()
