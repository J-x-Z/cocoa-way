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
        build_status_mark();
        println!("cargo:rustc-link-lib=framework=CoreGraphics");
        println!("cargo:rustc-link-lib=framework=QuartzCore");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}

// A source build only needs the small, precomputed light curve, not AetherLang.
#[cfg(target_os = "macos")]
fn build_status_mark() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut data = String::new();
    for (name, path) in [
        ("Menu", "assets/MenuTemplate.svg"),
        ("Inside", "assets/AppIcon.icon/Assets/Inside.svg"),
        ("Fold", "assets/AppIcon.icon/Assets/Fold.svg"),
        ("Edge", "assets/AppIcon.icon/Assets/Edge.svg"),
    ] {
        println!("cargo:rerun-if-changed={path}");
        let svg = std::fs::read_to_string(path).expect("missing icon layer");
        data.push_str(&format!("static NSString *const CW{name}SVG = @{svg:?};\n"));
    }
    let table = "assets/quantum/light.csv";
    println!("cargo:rerun-if-changed={table}");
    let csv = std::fs::read_to_string(table).expect("missing light curve");
    data.push_str("static const CWLight CWCurve[] = {\n");
    for (i, row) in csv.lines().skip(1).enumerate() {
        let values: Vec<_> = row.split(',').map(|v| v.parse::<f64>().unwrap()).collect();
        assert_eq!(values.len(), 4);
        assert!((values[0] - i as f64 / 24.0).abs() < 1e-8);
        assert!(values.iter().all(|v| v.abs() <= 1.0));
        data.push_str(&format!(
            "    {{{}, {}, {}}},\n",
            values[1], values[2], values[3]
        ));
    }
    assert_eq!(csv.lines().count(), 26);
    data.push_str("};\n");
    std::fs::write(out.join("CWMarkData.h"), data).unwrap();
    println!("cargo:rerun-if-changed=src/menu_bar/mark.m");
    cc::Build::new()
        .include(out)
        .file("src/menu_bar/mark.m")
        .flag("-fobjc-arc")
        .compile("cocoa_way_mark");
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
