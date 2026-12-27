use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/nextshot.ico");
    println!("cargo:rerun-if-changed=app.rc");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (mut cmd, file) = if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        let mut c = Command::new("rc.exe");
        let f = out.join("app.res");
        c.arg("/fo").arg(&f).arg("app.rc");
        (c, f)
    } else {
        let mut c = Command::new(if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        });
        let f = out.join("app.o");
        c.args(["-i", "app.rc", "-O", "coff", "-o"]).arg(&f);
        (c, f)
    };
    assert!(cmd
        .status()
        .expect("Install Windows SDK or MinGW windres")
        .success());
    println!("cargo:rustc-link-arg={}", file.display());
}
