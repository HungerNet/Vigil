cmake_minimum_required(VERSION 3.20)

# ── Version: version.yaml is the single source ("1.0-dev.9" → 1.0.9, "1.0-alpha.2" → 1.0.1002) ─────────────────────────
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
# As tools/make_mac_app.py: an alpha has a higher number than every dev version.
foreach(before IN ITEMS alpha:1000 beta:2000 rc:3000)
    string(REPLACE ":" ";" before "${before}")
    list(GET before 0 kind)
    list(GET before 1 more)
    if(VIGIL_VERSION_STRING MATCHES "-${kind}\\.")
        math(EXPR VIGIL_VERSION_PATCH "${VIGIL_VERSION_PATCH} + ${more}")
    endif()
endforeach()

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
configure_file(assets/version.h.in "${VIGIL_GENERATED_DIR}/core/version.h" @ONLY)
include_directories("${VIGIL_GENERATED_DIR}")

# Every program of a configuration goes to one folder, whatever the generator: build/<config>.
set(VIGIL_OUT "${CMAKE_BINARY_DIR}/$<CONFIG>")
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "${VIGIL_OUT}")

# ── The Rust workspace ───────────────────────────────────────────────────────────────────────
find_program(CARGO cargo HINTS "$ENV{USERPROFILE}/.cargo/bin" REQUIRED)
# rust/.cargo/config.toml puts every Rust target on the static CRT (/MT): the products need no runtime library
# installed. Without it cargo silently builds against the dynamic CRT.
if(NOT EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/rust/.cargo/config.toml")
    message(FATAL_ERROR "rust/.cargo/config.toml is missing (static CRT, RUST_PLAN.md §6.2). "
                        "It is part of the repository; restore it (git checkout -- rust/.cargo/config.toml).")
endif()
set(VIGIL_CARGO_TARGET "${CMAKE_BINARY_DIR}/cargo")
file(GLOB_RECURSE VIGIL_RUST_SOURCES CONFIGURE_DEPENDS
     "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/*.rs" "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/*.inc"
     "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/*/Cargo.toml" "${CMAKE_CURRENT_SOURCE_DIR}/java/classes/*.class")
list(APPEND VIGIL_RUST_SOURCES "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.lock"
     "${CMAKE_CURRENT_SOURCE_DIR}/rust/.cargo/config.toml" "${CMAKE_CURRENT_SOURCE_DIR}/rust/rust-toolchain.toml")

# One cargo command for a product, with this build's version and build ID; `copies` are "<cargo's file>|<our file>".
# cargo decides itself what it must compile again; CMake runs it when a source changed. The products are built
# under profiles with an output folder of their own (rust/Cargo.toml), so that a plain `cargo build` in the
# workspace, which has neither resources nor version, never overwrites them.
function(vigil_cargo_product target profile)
    cmake_parse_arguments(P "" "COMMENT" "ENV;ARGS;COPIES;DEPENDS" ${ARGN})
    set(stamp "${CMAKE_BINARY_DIR}/stamps/$<CONFIG>/${target}.stamp")
    set(copies "")
    foreach(copy ${P_COPIES})
        string(REPLACE "|" ";" copy "${copy}")
        list(GET copy 0 from)
        list(GET copy 1 to)
        list(APPEND copies COMMAND "${CMAKE_COMMAND}" -E copy "${VIGIL_CARGO_TARGET}/${profile}/${from}" "${VIGIL_OUT}/${to}")
    endforeach()
    add_custom_command(OUTPUT "${stamp}"
        COMMAND "${CMAKE_COMMAND}" -E env CARGO_TARGET_DIR=${VIGIL_CARGO_TARGET}
                "VIGIL_VERSION=${VIGIL_VERSION_STRING}" "VIGIL_BUILD_ID=${VIGIL_BUILD_ID}" ${P_ENV}
                "${CARGO}" build --profile ${profile} ${P_ARGS}
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${VIGIL_OUT}"
        ${copies}
        COMMAND "${CMAKE_COMMAND}" -E touch "${stamp}"
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/rust"
        # The header is regenerated with each new build ID.
        DEPENDS ${P_DEPENDS} ${VIGIL_RUST_SOURCES} "${VIGIL_GENERATED_DIR}/core/version.h"
        COMMENT "${P_COMMENT}"
        VERBATIM)
    add_custom_target(${target} ALL DEPENDS "${stamp}")
    set(${target}_STAMP "${stamp}" PARENT_SCOPE)
endfunction()

# ── Vigil.dll (the runtime, loaded into the game) and Vigil.exe (the only file users run) ────
# Both are Rust (RUST_PLAN.md P8, P10). CMake compiles their resources as object libraries, and cargo links the .res
# files into the binary (build.rs).
if(VIGIL_BUILD_DLL)
    # Fonts and version information.
    add_library(vigil_dll_res OBJECT assets/vigil.rc)
    vigil_cargo_product(Vigil dll
        ENV "VIGIL_DLL_RES=$<JOIN:$<TARGET_OBJECTS:vigil_dll_res>,|>"
        ARGS -p vigil-dll
        COPIES "vigil_dll.dll|Vigil.dll"
        DEPENDS vigil_dll_res $<TARGET_OBJECTS:vigil_dll_res>
        COMMENT "cargo build -p vigil-dll (Vigil.dll; static CRT, panic = unwind)")
    add_dependencies(Vigil vigil_dll_res)

    # Vigil.exe embeds Vigil.dll as a plain (uncompressed, unencrypted) resource and writes it to
    # a fixed, versioned path at run time. The embedding script is generated so it can name the
    # DLL's build location for any generator/configuration.
    set(VIGIL_EMBED_RC "${VIGIL_GENERATED_DIR}/launcher_embed_$<CONFIG>.rc")
    file(GENERATE OUTPUT "${VIGIL_EMBED_RC}"
         CONTENT "// Generated: Vigil.dll as resource 301 (VIGIL_RES_EMBEDDED_DLL in assets/resources.h).\n301 RCDATA \"${VIGIL_OUT}/Vigil.dll\"\n")
    set_source_files_properties("${VIGIL_EMBED_RC}" PROPERTIES GENERATED TRUE OBJECT_DEPENDS "${Vigil_STAMP}")

    # Icon, fonts, manifest, version information (assets/launcher.rc) and the embedded DLL. The harness
    # (vigil-launcher-harness) is built by the same command, with the same version and build, for the launcher
    # instruments.
    add_library(vigil_launcher_res OBJECT assets/launcher.rc "${VIGIL_EMBED_RC}")
    target_include_directories(vigil_launcher_res PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/assets" "${VIGIL_GENERATED_DIR}")
    add_dependencies(vigil_launcher_res Vigil)
    vigil_cargo_product(VigilApp launcher
        ENV "VIGIL_LAUNCHER_RES=$<JOIN:$<TARGET_OBJECTS:vigil_launcher_res>,|>"
        ARGS -p vigil-launcher --bins
        COPIES "vigil-launcher.exe|Vigil.exe"
        DEPENDS vigil_launcher_res $<TARGET_OBJECTS:vigil_launcher_res>
        COMMENT "cargo build -p vigil-launcher (Vigil.exe; static CRT, panic = unwind)")
    add_dependencies(VigilApp vigil_launcher_res Vigil)
endif()

# ── Tests ────────────────────────────────────────────────────────────────────────────────────
if(VIGIL_BUILD_TESTS)
    enable_testing()
    find_package(Python3 COMPONENTS Interpreter REQUIRED)

    # The launcher instruments' test programs (P8_PLAN.md §2.1). VigilLauncherProbe is the game as the launcher sees it,
    # signalling with Vigil.dll's own handshake code (vigil-handshake), and the test runtimes are what the
    # instruments inject instead of Vigil.dll: empty, each with another version resource.
    vigil_cargo_product(VigilLauncherProbe launcher
        ARGS -p vigil-testgame
        COPIES "vigil-testgame.exe|VigilLauncherProbe.exe"
        COMMENT "cargo build -p vigil-testgame (VigilLauncherProbe.exe)")
    if(VIGIL_BUILD_DLL)
        add_dependencies(VigilLauncherProbe VigilApp)   # the same cargo folder: one after the other
    endif()
    add_library(VigilTestRuntime SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime.rc)
    add_library(VigilTestRuntimeBare SHARED tests/launcher/test_runtime.cpp)
    add_library(VigilTestRuntimeOld SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime_old.rc)
    add_library(VigilTestRuntimeOtherBuild SHARED tests/launcher/test_runtime.cpp tests/launcher/test_runtime_other_build.rc)
    foreach(t VigilTestRuntime VigilTestRuntimeBare VigilTestRuntimeOld VigilTestRuntimeOtherBuild)
        target_include_directories(${t} PRIVATE "${VIGIL_GENERATED_DIR}")
    endforeach()

    # RUST_PLAN.md P8: the launcher instruments (tools/ci/launcher_parity.py, P8_PLAN.md §4). Vigil.exe
    # (the Rust launcher, which every build with the DLL makes) against the frozen references recorded
    # from the C++ launcher (tests/fixtures/launcher-reference): --version, the self-check on intact and
    # damaged copies, the window's frames at five scales (drawn in memory, pixels at tolerance 0; the graphics
    # card's close to them), 51 flow scenarios against the probe game (steps, outcome, files, log,
    # shortcuts), the Vigil that waits beside the clock, updates, the window score and the string catalog. Not under VIGIL_BUILD_RUST: it needs only this build.
    if(VIGIL_BUILD_DLL)
        add_test(NAME launcher_parity
                 COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/launcher_parity.py"
                         --build "${VIGIL_OUT}" --rust-dir "${VIGIL_CARGO_TARGET}/launcher"
                         --scratch "${CMAKE_BINARY_DIR}/launcher-parity")
        set_tests_properties(launcher_parity PROPERTIES TIMEOUT 3600)
        # P10_PLAN.md §6, Vigil.dll by itself: the shape of the file (V10), and a start that is refused or fails in a
        # throwaway process (V5): the launcher is told, nothing is left behind, the process lives on.
        set(checks "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/platform_checks.py")
        add_test(NAME platform_shape COMMAND "${Python3_EXECUTABLE}" "${checks}" shape --dll "${VIGIL_OUT}/Vigil.dll")
        add_test(NAME platform_unload
                 COMMAND "${Python3_EXECUTABLE}" "${checks}" unload --dll "${VIGIL_OUT}/Vigil.dll" --runs 3
                         --work "${CMAKE_BINARY_DIR}/platform-unload")
        set_tests_properties(platform_unload PROPERTIES TIMEOUT 600)

        # The Vigil mod (docs/plans/MOD.md): one file for Fabric, NeoForge and Forge 1.8.9 with this Vigil.dll in it. Its
        # tests: the file, and what it does in a Java program (skipped without a JDK).
        file(GLOB_RECURSE VIGIL_MOD_SOURCES CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/java/mod/meta/*"
             "${CMAKE_CURRENT_SOURCE_DIR}/java/mod/classes/*.class")
        set(VIGIL_MOD "${VIGIL_OUT}/Vigil-mod.jar")
        add_custom_command(OUTPUT "${CMAKE_BINARY_DIR}/vigil-mod.stamp"
            COMMAND "${Python3_EXECUTABLE}" -B "${CMAKE_CURRENT_SOURCE_DIR}/tools/make_mod.py" --dll "${VIGIL_OUT}/Vigil.dll" --out "${VIGIL_MOD}"
            COMMAND "${CMAKE_COMMAND}" -E touch "${CMAKE_BINARY_DIR}/vigil-mod.stamp"
            DEPENDS "${Vigil_STAMP}" ${VIGIL_MOD_SOURCES} "${CMAKE_CURRENT_SOURCE_DIR}/tools/make_mod.py" "${CMAKE_CURRENT_SOURCE_DIR}/version.yaml"
                    "${CMAKE_CURRENT_SOURCE_DIR}/rust/crates/vigil-handshake/src/score.rs"
            VERBATIM)
        add_custom_target(VigilMod ALL DEPENDS "${CMAKE_BINARY_DIR}/vigil-mod.stamp")
        add_dependencies(VigilMod Vigil)
        set(checks "${CMAKE_CURRENT_SOURCE_DIR}/tools/ci/mod_checks.py")
        foreach(t file loads)
            add_test(NAME mod_${t} COMMAND "${Python3_EXECUTABLE}" -B "${checks}" ${t} --dll "${VIGIL_OUT}/Vigil.dll"
                                           --work "${CMAKE_BINARY_DIR}/mod-${t}")
        endforeach()
        set_tests_properties(mod_loads PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 300)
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
        # Another overlay for it (P10_PLAN.md §4, I4).
        add_library(VigilTestOverlay SHARED tests/probe-game/overlay/overlay.cpp)
        target_link_libraries(VigilTestOverlay PRIVATE user32)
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
    # built-in themes x scales 1 and 1.5 through the toolkit; where there is a graphics card, while OpenGL is as a game may
    # leave it. Through the runtime's own host and drivers (vigil-app-preview): every page, tab, overlay and state x the 9
    # themes x scales 0.8, 1 and 1.4, frame digests and focus, navigation, label and search probes; every mutating
    # workflow; the driver's failure handling; every setting's declaration. The frames are drawn in memory, the same on
    # every computer; a graphics card's must be close to them (docs/plans/DRAWING.md). runtime_ui_memory: the memory of a
    # page does not grow with the number of its frames; that is about the graphics card's driver, so it exits 77 without one.
    add_test(NAME toolkit_parity
             COMMAND "${Python3_EXECUTABLE}" "${tools}/toolkit_parity.py" --rust "${bin}/vigil-preview.exe"
                     --scenes "${fixtures}/ui/gallery" --work "${CMAKE_BINARY_DIR}/toolkit-parity")
    # The same scenes with modern OpenGL, oldest and newest: what newer versions of Minecraft draw with. Exits 77 without it.
    add_test(NAME toolkit_parity_core
             COMMAND "${Python3_EXECUTABLE}" "${tools}/toolkit_parity.py" --rust "${bin}/vigil-preview.exe" --core 32,46
                     --themes 0,4 --scenes "${fixtures}/ui/gallery" --work "${CMAKE_BINARY_DIR}/toolkit-parity-core")
    set_tests_properties(toolkit_parity toolkit_parity_core PROPERTIES PROCESSORS 4)
    set_tests_properties(toolkit_parity_core PROPERTIES SKIP_RETURN_CODE 77)
    add_test(NAME runtime_ui_memory
             COMMAND "${Python3_EXECUTABLE}" "${tools}/ui_memory.py" --preview "${bin}/vigil-app-preview.exe"
                     --work "${CMAKE_BINARY_DIR}/runtime-ui_memory")
    add_test(NAME runtime_ui_memory_core
             COMMAND "${Python3_EXECUTABLE}" "${tools}/ui_memory.py" --preview "${bin}/vigil-app-preview.exe" --core 32
                     --pages overview,players --work "${CMAKE_BINARY_DIR}/runtime-ui_memory_core")
    set_tests_properties(runtime_ui_memory runtime_ui_memory_core PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 600)
    foreach(t page_parity ui_workflows ui_switch ui_declarations)
        add_test(NAME runtime_${t}
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/${t}.py" --preview "${bin}/vigil-app-preview.exe"
                         --work "${CMAKE_BINARY_DIR}/runtime-${t}")
        set_tests_properties(runtime_${t} PROPERTIES TIMEOUT 3600)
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
    #   runtime_probe_overlay  another overlay in the game, before and after Vigil (P10_PLAN.md V6)
    #   runtime_ends       the game's end in every way: what is on the disk, how long it takes (P10_PLAN.md V7, V12)
    #   runtime_failure    D11 (V14): a panic planted in each entry restarts the runtime once and stops it at the
    #                      second; the game runs to its end. A failing start is refused and leaves the game alone
    #   runtime_perf       V15: the frame's and the world pass's cost, at most 1.10 x the C++ runtime's, frozen by machine
    #   runtime_probe_gl   V13: the world pass's pixels and GL state, on the renderer they were recorded on
    # Without a JDK or a GL window they exit 77 and CTest reports them skipped. Up to eight games run at once and
    # their events follow Vigil's real-time timers, or cost is measured: nothing else beside them.
    if(VIGIL_BUILD_DLL AND TARGET VigilProbeHost)
        set(game --dll "${VIGIL_OUT}/Vigil.dll" --host "$<TARGET_FILE:VigilProbeHost>")
        add_test(NAME runtime_probe
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" probe ${game} --harness "${harness}"
                         --work "${CMAKE_BINARY_DIR}/runtime_probe")
        add_test(NAME runtime_probe_jni
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" probe ${game} --harness "${harness}"
                         --work "${CMAKE_BINARY_DIR}/runtime_probe_jni"
                         --variant jni-1 --variant jni-2 --variant jni-3 --variant jni-4)
        add_test(NAME runtime_probe_overlay
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" probe ${game} --harness "${harness}"
                         --overlay "$<TARGET_FILE:VigilTestOverlay>" --work "${CMAKE_BINARY_DIR}/runtime_probe_overlay")
        add_test(NAME runtime_ends
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" ends ${game} --harness "${harness}"
                         --work "${CMAKE_BINARY_DIR}/runtime_ends")
        add_test(NAME runtime_failure
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" failure ${game} --work "${CMAKE_BINARY_DIR}/runtime_failure")
        add_test(NAME runtime_perf
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" perf ${game} --work "${CMAKE_BINARY_DIR}/runtime_perf")
        add_test(NAME runtime_probe_gl
                 COMMAND "${Python3_EXECUTABLE}" "${tools}/runtime_parity.py" gl ${game} --work "${CMAKE_BINARY_DIR}/runtime_probe_gl")
        set_tests_properties(runtime_probe runtime_probe_jni runtime_probe_overlay runtime_ends runtime_failure runtime_perf PROPERTIES
                             SKIP_RETURN_CODE 77 TIMEOUT 1800 RUN_SERIAL TRUE)
        set_tests_properties(runtime_probe_gl PROPERTIES SKIP_RETURN_CODE 77 TIMEOUT 600)
    endif()
endif()
