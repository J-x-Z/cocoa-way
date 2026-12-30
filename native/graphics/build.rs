// The checked-in translation is emitted by Aether Core 0.4.1, not a second
// implementation. Explicit LLVM builds use the same source and host ABI.
fn main() {
    println!("cargo:rustc-check-cfg=cfg(cw_aether_surface)");
    #[cfg(feature = "std")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        build_surface();
    }
}

#[cfg(feature = "std")]
fn build_surface() {
    use sha2::{Digest, Sha256};
    use std::{env, fs, path::PathBuf, process::Command};

    let source = "surface.aeth";
    let generated = "surface.c";
    println!("cargo:rerun-if-env-changed=COCOA_WAY_AETHC_CORE");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-changed={generated}");
    let digest = |p: &str| format!("{:x}", Sha256::digest(fs::read(p).expect("surface source")));
    let mut build = cc::Build::new();
    let backend = if let Some(compiler) = env::var_os("COCOA_WAY_AETHC_CORE") {
        assert_eq!(
            env::var_os("HOST"),
            env::var_os("TARGET"),
            "use the C translation when cross-compiling"
        );
        let compiler = PathBuf::from(compiler);
        assert!(compiler.is_absolute(), "use an absolute path to aethc-core");
        println!("cargo:rerun-if-changed={}", compiler.display());
        let obj = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("cw_surface.o");
        let minimum = env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| {
            if cfg!(target_arch = "aarch64") {
                "11.0"
            } else {
                "10.12"
            }
            .into()
        });
        let status = Command::new(compiler)
            .env("MACOSX_DEPLOYMENT_TARGET", minimum)
            .args(["--backend", "llvm", "--emit-obj", "-O3", source, "-o"])
            .arg(&obj)
            .status()
            .expect("run Aether Core compiler");
        assert!(status.success(), "Aether Core surface compilation failed");
        build.object(obj);
        "aether-llvm"
    } else {
        assert_eq!(
            digest(source),
            "c0e683e69f8bcabaa5daff72526e41f91c3681863c144e5b4433a8a781835c7b",
            "regenerate surface.c and update the source pair, or set COCOA_WAY_AETHC_CORE"
        );
        assert_eq!(
            digest(generated),
            "610d94235f4074b7fafd8b419392ef131c51f734067a7948ef9a0af8c8f4e650",
            "generated surface.c does not match the pinned translation"
        );
        build
            .file(generated)
            .opt_level(3)
            .flag("-fno-strict-aliasing")
            .flag("-Wno-unused-function");
        "aether-c"
    };
    build.compile("cw_surface");
    println!("cargo:rustc-cfg=cw_aether_surface");
    println!("cargo:rustc-env=CW_SURFACE_ENGINE={backend}");
}
