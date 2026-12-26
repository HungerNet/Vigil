//! `VIGIL_FILE`, the Vigil mod's file, which Vigil Inject then carries inside itself. Without it, it looks for the file in its own folder.

fn main() {
    println!("cargo:rerun-if-env-changed=VIGIL_FILE");
    let file = std::env::var("VIGIL_FILE").ok().filter(|f| !f.is_empty()).map(|f| {
        println!("cargo:rerun-if-changed={f}");
        std::fs::read(&f).unwrap_or_else(|e| panic!("VIGIL_FILE={f}: {e}"))
    });
    let to = std::path::Path::new(&std::env::var_os("OUT_DIR").expect("cargo says it")).join("Vigil.jar");
    std::fs::write(to, file.unwrap_or_default()).expect("the build folder can be written to");
}
