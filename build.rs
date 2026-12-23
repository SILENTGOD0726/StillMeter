use std::{env, path::PathBuf, process::Command};
fn main() {
    for file in ["app.rc", "assets/needle.ico", "app.manifest"] {
        println!("cargo:rerun-if-changed={file}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let gnu = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu";
    let obj = out.join(if gnu { "app.o" } else { "app.res" });
    let status = if gnu {
        Command::new("windres")
            // The .rc has no macros. Avoid invoking a GCC preprocessor from a path with spaces.
            .args(["--preprocessor=type", "app.rc", "-O", "coff", "-o"])
            .arg(&obj)
            .status()
    } else {
        Command::new("rc")
            .args(["/nologo", "/fo"])
            .arg(&obj)
            .arg("app.rc")
            .status()
    };
    assert!(status
        .expect("Install windres or Windows SDK rc.exe")
        .success());
    println!("cargo:rustc-link-arg={}", obj.display());
}
