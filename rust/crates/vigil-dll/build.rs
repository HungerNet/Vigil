//! Vigil.dll's resources from CMake: VIGIL_DLL_RES, the compiled resources, '|'-separated .res files (assets/vigil.rc:
//! fonts, version information). Without them (cargo test, clippy) the DLL has no fonts and no version, and no launcher
//! accepts it. The version and build ID in the code come from VIGIL_VERSION and VIGIL_BUILD_ID (`vigil-runtime`).

fn main() {
    println!("cargo:rerun-if-env-changed=VIGIL_DLL_RES");
    let Ok(res) = std::env::var("VIGIL_DLL_RES") else { return };
    for file in res.split('|').filter(|f| !f.is_empty()) {
        println!("cargo:rerun-if-changed={file}");
        println!("cargo:rustc-cdylib-link-arg={file}");
    }
}
