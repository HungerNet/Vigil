//! What the program is built with: `VIGIL_VERSION`, as the other programs, and `VIGIL_FILE`, the Vigil mod's file, which it then carries inside itself.
//! Without the second it looks for the file in its own folder.

fn main() {
    for var in ["VIGIL_VERSION", "VIGIL_FILE"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    let version = std::env::var("VIGIL_VERSION").unwrap_or_else(|_| "0.0-unbuilt".to_string());
    println!("cargo:rustc-env=VIGIL_VERSION={version}");
    let file = std::env::var("VIGIL_FILE").ok().filter(|f| !f.is_empty()).map(|f| {
        println!("cargo:rerun-if-changed={f}");
        std::fs::read(&f).unwrap_or_else(|e| panic!("VIGIL_FILE={f}: {e}"))
    });
    let to = std::path::Path::new(&std::env::var_os("OUT_DIR").expect("cargo says it")).join("Vigil.jar");
    std::fs::write(to, file.unwrap_or_default()).expect("the build folder can be written to");
}
