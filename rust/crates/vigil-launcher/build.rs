//! Vigil.exe's build inputs from CMake (P8_PLAN.md §3.2):
//!
//!   VIGIL_VERSION       the product version ("1.0-dev.31"), as version.yaml gives it
//!   VIGIL_BUILD_ID      the build ID both binaries carry ("<commit>.<UTC time>")
//!   VIGIL_LAUNCHER_RES  the compiled resources, '|'-separated .res files (assets/launcher.rc: icon,
//!                       fonts, manifest, version information; the generated 301 RCDATA: Vigil.dll),
//!                       linked into the `vigil-launcher` binary only
//!
//! Without them (cargo test, clippy) the crate builds with a placeholder version and no resources: such
//! a binary fails its own --self-check, by design.

fn main() {
    for var in ["VIGIL_VERSION", "VIGIL_BUILD_ID", "VIGIL_LAUNCHER_RES"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let version = std::env::var("VIGIL_VERSION").unwrap_or_else(|_| "0.0-unbuilt".to_string());
    let build = std::env::var("VIGIL_BUILD_ID").unwrap_or_else(|_| "unbuilt".to_string());
    println!("cargo:rustc-env=VIGIL_VERSION={version}");
    println!("cargo:rustc-env=VIGIL_BUILD_ID={build}");
    if let Ok(res) = std::env::var("VIGIL_LAUNCHER_RES") {
        for file in res.split('|').filter(|f| !f.is_empty()) {
            println!("cargo:rerun-if-changed={file}");
            println!("cargo:rustc-link-arg-bin=vigil-launcher={file}");
        }
        // The manifest is a resource (assets/vigil.exe.manifest via launcher.rc), as in the C++ build.
        println!("cargo:rustc-link-arg-bin=vigil-launcher=/MANIFEST:NO");
    }
}
