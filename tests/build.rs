use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=tools/metal.m");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "macos" {
        return;
    }
    let obj = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("metal.o");
    assert!(
        Command::new("xcrun")
            .args(["clang", "-fobjc-arc", "-O2", "-c", "tools/metal.m", "-o"])
            .arg(&obj)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg-bin=appbench={}", obj.display());
    for name in ["Metal", "QuartzCore"] {
        println!("cargo:rustc-link-arg-bin=appbench=-Wl,-framework,{name}");
    }
}
