fn main() {
    println!("cargo:rerun-if-changed=src/touch.m");
    cc::Build::new()
        .file("src/touch.m")
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .compile("touch");
    for framework in ["LocalAuthentication", "Foundation", "Security"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
    tauri_build::build()
}
