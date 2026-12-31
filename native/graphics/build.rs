// The checked-in C translations are emitted by Aether Core 0.4.1.
// Explicit LLVM builds use the same sources and host ABI.
#[cfg(feature = "guest-pixels")]
fn build_guest_coverage() {
    use std::{env, path::PathBuf, process::Command};

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=COCOA_WAY_AETHC_CORE");
    let Some(cc) = env::var_os("COCOA_WAY_AETHC_CORE").map(PathBuf::from) else {
        return;
    };
    if env::var("TARGET").as_deref() != Ok("aarch64-unknown-linux-musl") {
        return;
    }
    // A pure integer guest object. Never link the host SDK into the Linux bridge.
    let src = "core/opaque.aeth";
    let llvm = cc
        .parent()
        .expect("absolute Aether compiler")
        .join("llvm/bin");
    let ar = llvm.join("llvm-ar");
    for p in [cc.as_path(), ar.as_path(), std::path::Path::new(src)] {
        println!("cargo:rerun-if-changed={}", p.display());
    }
    let obj = out.join("coverage.o");
    assert!(
        Command::new(&cc)
            .args([
                "--target",
                "aarch64-unknown-linux-gnu",
                "--backend",
                "llvm",
                "--emit-obj",
                "-O3",
                src,
                "-o"
            ])
            .arg(&obj)
            .env(
                "PATH",
                env::join_paths([
                    llvm.as_path(),
                    std::path::Path::new("/usr/bin"),
                    std::path::Path::new("/bin")
                ])
                .unwrap()
            )
            .status()
            .unwrap()
            .success(),
        "failed to compile the guest coverage reduction"
    );
    assert!(
        Command::new(ar)
            .args(["--format=gnu", "rcs"])
            .arg(out.join("libcoverage.a"))
            .arg(obj)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=coverage");
    println!("cargo:rustc-cfg=cw_layer_aether");
}

fn main() {
    println!("cargo:rustc-check-cfg=cfg(cw_layer_aether)");
    #[cfg(feature = "guest-pixels")]
    build_guest_coverage();
    println!("cargo:rustc-check-cfg=cfg(cw_aether_surface)");
    #[cfg(feature = "std")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-env-changed=COCOA_WAY_AETHC_CORE");
        println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
        let backend = build_kernel(
            "cw_surface",
            "surface.aeth",
            "surface.c",
            "4a1020cc5c2a1bbcbb0a41fe3042fc1c02dfca5ec9bd834923716914cf8ab35a",
            "e1e256eee245a4db40b62160fb8d021bce5fa468780995059d1c96861a5eaaeb",
        );
        println!("cargo:rustc-cfg=cw_aether_surface");
        println!("cargo:rustc-env=CW_SURFACE_ENGINE={backend}");
        #[cfg(feature = "game-session")]
        build_input();
    }
}

#[cfg(feature = "game-session")]
fn build_input() {
    for path in ["core/gamepad.h", "input/gamepad.m", "input/viewport.m"] {
        println!("cargo:rerun-if-changed={path}");
    }
    cc::Build::new()
        .include("core")
        .files(["input/gamepad.m", "input/viewport.m"])
        .flag("-fobjc-arc")
        .flag("-fblocks")
        .opt_level(2)
        .compile("cw_game_input");
    build_kernel(
        "cw_pad_codec",
        "core/gamepad.aeth",
        "input/codec.c",
        "3b232dcb51df8c63884716392ca0d945942827244ddb618eec6e51e2c68f4c91",
        "5e8f83d37b6d52f76501f6ae1edadda4f5f929ea0859e380b694280ce30ce87c",
    );
    for framework in ["GameController", "AppKit", "Foundation"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
    println!("cargo:rustc-link-lib=dylib=objc");
}

#[cfg(feature = "std")]
fn build_kernel(
    library: &str,
    source: &str,
    generated: &str,
    source_pin: &str,
    generated_pin: &str,
) -> &'static str {
    use sha2::{Digest, Sha256};
    use std::{env, fs, path::PathBuf, process::Command};

    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-changed={generated}");
    let digest = |p: &str| format!("{:x}", Sha256::digest(fs::read(p).expect("kernel source")));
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
        let obj = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{library}.o"));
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
        assert!(status.success(), "Aether Core compilation failed: {source}");
        build.object(obj);
        "aether-llvm"
    } else {
        assert_eq!(
            digest(source),
            source_pin,
            "regenerate {generated} and update the source pair, or set COCOA_WAY_AETHC_CORE"
        );
        assert_eq!(
            digest(generated),
            generated_pin,
            "{generated} does not match the pinned translation"
        );
        if generated == "input/codec.c" {
            // Core 0.4.1 emits unused a0_unit temporaries after void put16 calls.
            build.flag("-Wno-unused-variable");
        }
        build
            .file(generated)
            .opt_level(3)
            .flag("-fno-strict-aliasing")
            .flag("-Wno-unused-function");
        "aether-c"
    };
    build.compile(library);
    backend
}
