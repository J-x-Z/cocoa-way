#[path = "build_support/app_pins.rs"]
mod app_pins;

fn main() {
    app_pins::generate();

    #[cfg(target_os = "macos")]
    {
        // Use pkg-config so Homebrew/Nix/other setups can resolve dependencies.
        check_pkg_config("xkbcommon", "libxkbcommon");
        // AetherGlass's native AetherLang output is checked in so source builds
        // and Homebrew don't need the compiler or a WebView at runtime.
        let field = "src/container_mode/glass/backdrop.c";
        println!("cargo:rerun-if-changed={field}");
        cc::Build::new()
            .file(field)
            .opt_level(2)
            .flag("-fno-builtin")
            .warnings(false)
            .compile("cocoa_way_glass");
        let opening = "src/container_mode/glass/opening.m";
        println!("cargo:rerun-if-changed={opening}");
        cc::Build::new()
            .file(opening)
            .flag("-fobjc-arc")
            .compile("cocoa_way_opening");
        println!("cargo:rustc-link-lib=framework=CoreGraphics");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}

#[cfg(target_os = "macos")]
fn check_pkg_config(pkg: &str, brew_formula: &str) {
    if pkg_config::probe_library(pkg).is_ok() {
        return;
    }

    eprintln!();
    eprintln!("╔══════════════════════════════════════════════════════════════╗");
    eprintln!("║  ERROR: Missing dependency '{}'", pkg);
    eprintln!("╠══════════════════════════════════════════════════════════════╣");
    eprintln!("║  Make sure pkg-config can find it.                           ║");
    eprintln!("║                                                              ║");
    eprintln!("║  Homebrew:                                                   ║");
    eprintln!("║    brew install {}", brew_formula);
    eprintln!("║                                                              ║");
    eprintln!("║  Then rebuild:                                               ║");
    eprintln!("║    cargo clean && cargo build --release                      ║");
    eprintln!("╚══════════════════════════════════════════════════════════════╝");
    eprintln!();
    std::process::exit(1);
}
