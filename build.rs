// Ubuntu desktops can have the runtime library without the development symlink.
fn main() {
    #[cfg(target_os = "linux")]
    {
        let lib = std::path::Path::new("/usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so");
        let runtime = lib.with_extension("so.0");
        if !lib.exists() && runtime.exists() && std::env::var("HOST") == std::env::var("TARGET") {
            let dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
            let link = dir.join("libxkbcommon-x11.so");
            if !link.exists() {
                std::os::unix::fs::symlink(runtime, link).unwrap();
            }
            println!("cargo:rustc-link-search=native={}", dir.display());
        }
    }
}
