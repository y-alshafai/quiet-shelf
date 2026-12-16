use std::{env, path::PathBuf, process::Command};

fn main() {
    for asset in ["QuietShelf.rc", "QuietShelf.ico", "QuietShelf.manifest"] {
        println!("cargo:rerun-if-changed=assets/{asset}");
    }
    let target = env::var("TARGET").expect("Rust target");
    if !target.contains("windows") {
        return;
    }
    let arch = target.split('-').next().expect("target architecture");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("build output"));
    let resource = out.join("quiet-shelf-res.o");
    let compiler = env::var_os("QUIET_SHELF_WINDRES")
        .unwrap_or_else(|| format!("{arch}-w64-mingw32-windres").into());
    let status = Command::new(compiler)
        .args(["-i", "assets/QuietShelf.rc", "-O", "coff", "-o"])
        .arg(&resource)
        .status()
        .expect("LLVM-MinGW resource compiler");
    assert!(status.success(), "resource compilation failed");
    println!("cargo:rustc-link-arg-bin=QuietShelf={}", resource.display());
}
