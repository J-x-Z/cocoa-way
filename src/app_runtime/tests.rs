use super::*;

fn put16(b: &mut [u8], at: usize, n: u16) {
    b[at..at + 2].copy_from_slice(&n.to_le_bytes());
}

fn put32(b: &mut [u8], at: usize, n: u32) {
    b[at..at + 4].copy_from_slice(&n.to_le_bytes());
}

fn windows(machine: u16, magic: u16) -> Vec<u8> {
    let mut b = vec![0; 512];
    b[..2].copy_from_slice(b"MZ");
    put32(&mut b, 60, 128);
    b[128..132].copy_from_slice(b"PE\0\0");
    put16(&mut b, 132, machine);
    put16(&mut b, 134, 1);
    put16(&mut b, 148, if magic == 0x10b { 224 } else { 240 });
    put16(&mut b, 150, 2);
    put16(&mut b, 152, magic);
    put16(&mut b, 220, 3);
    b
}

fn linux(machine: u16, class: u8) -> Vec<u8> {
    let size = if class == 1 { 52 } else { 64 };
    let mut b = vec![0; size];
    b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    b[4] = class;
    put16(&mut b, 16, 2);
    put16(&mut b, 18, machine);
    put32(&mut b, 20, 1);
    put32(&mut b, 24, 0x1000);
    put16(&mut b, if class == 1 { 40 } else { 52 }, size as u16);
    b
}

fn installer() -> Vec<u8> {
    let mut b = vec![0; 1536];
    b[..8].copy_from_slice(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1");
    put16(&mut b, 26, 3);
    put16(&mut b, 28, 0xfffe);
    put16(&mut b, 30, 9);
    put16(&mut b, 32, 6);
    put32(&mut b, 44, 1);
    put32(&mut b, 48, 1);
    let root = &mut b[1024..];
    for (i, unit) in "Root Entry".encode_utf16().enumerate() {
        put16(root, 2 * i, unit);
    }
    put16(root, 64, 22);
    root[66] = 5;
    put32(root, 80, 0x000c_1084);
    root[88] = 0xc0;
    root[95] = 0x46;
    b
}

#[test]
fn pe_machine_and_optional_header_must_agree() {
    for (machine, magic, arch) in [
        (0x014c, 0x10b, "x86"),
        (0x8664, 0x20b, "x86_64"),
        (0xaa64, 0x20b, "arm64"),
    ] {
        let b = windows(machine, magic);
        assert_eq!(detect(&b), Some(("pe", arch, "pe_executable")));
    }
    assert_eq!(detect(&windows(0x8664, 0x10b)), None);
    assert_eq!(detect(&windows(0x8664, 0x20b)[..392]), None);
    for (offset, value) in [
        (128, 0),
        (150, 0x2002),
        (150, 0),
        (220, 10),
        (148, u16::MAX),
    ] {
        let mut b = windows(0xaa64, 0x20b);
        put16(&mut b, offset, value);
        assert_eq!(detect(&b), None);
    }
}

#[test]
fn elf_machine_class_and_appimage_marker() {
    for (machine, class, arch) in [(3, 1, "x86"), (62, 2, "x86_64"), (183, 2, "arm64")] {
        let mut b = linux(machine, class);
        assert_eq!(detect(&b), Some(("elf", arch, "elf_executable")));
        put16(&mut b, 16, 3);
        b[8..11].copy_from_slice(b"AI\x01");
        assert_eq!(detect(&b), Some(("appimage", arch, "appimage_type_1")));
        b[10] = 2;
        assert_eq!(detect(&b), Some(("appimage", arch, "appimage_type_2")));
        b[10] = 3;
        assert_eq!(detect(&b).unwrap().0, "elf");
        put32(&mut b, 24, 0);
        assert_eq!(detect(&b), None);
    }
    assert_eq!(detect(&linux(183, 1)), None);
    for (offset, value) in [(4, 0), (5, 2), (6, 0), (7, 9), (16, 1), (52, 0)] {
        let mut b = linux(62, 2);
        b[offset] = value;
        assert_eq!(detect(&b), None);
    }
}

#[test]
fn installer_requires_msi_class_on_the_root_storage() {
    let mut b = installer();
    assert_eq!(detect(&b), Some(("msi", "unknown", "msi_database_clsid")));
    b[1104] = 0x86; // transform, not an installer
    assert_eq!(detect(&b), None);
    b[1104] = 0x84;
    b[1090] = 2;
    assert_eq!(detect(&b), None);
    put32(&mut b, 48, 0);
    b[1090] = 5;
    assert_eq!(detect(&b), None);
}

#[test]
fn truncated_and_extreme_binary_headers() {
    for b in [linux(62, 2), windows(0x8664, 0x20b), installer()] {
        for n in 0..b.len().min(256) {
            assert_eq!(detect(&b[..n]), None);
        }
    }
    for offset in [0, 63, HEADER_LIMIT as u32, u32::MAX] {
        let mut b = windows(0x8664, 0x20b);
        put32(&mut b, 60, offset);
        assert_eq!(detect(&b), None);
        let mut b = installer();
        put32(&mut b, 48, offset);
        assert_eq!(detect(&b), None);
    }
}

const DESKTOP: &str = "# local\n[Desktop Entry]\r\nType=Application\nName=PrivateTitle\nExec=flatpak run org.example.Secret\n";
const REFERENCE: &str = "[Flatpak Ref]\nName=org.example.Secret\nUrl=https://example.invalid\n";

#[test]
fn desktop_and_flatpak_require_markers_in_the_right_group() {
    assert_eq!(
        detect(DESKTOP.as_bytes()),
        Some(("desktop", "unknown", "desktop_application"))
    );
    let with_id = format!("{DESKTOP}X-Flatpak=org.example.Secret\n");
    assert_eq!(
        detect(with_id.as_bytes()),
        Some(("flatpak", "unknown", "flatpak_desktop"))
    );
    assert_eq!(
        detect(REFERENCE.as_bytes()),
        Some(("flatpak", "unknown", "flatpak_ref"))
    );
    let other_group = format!("{DESKTOP}[Desktop Action New]\nX-Flatpak=org.example.Secret\n");
    assert_eq!(detect(other_group.as_bytes()).unwrap().0, "desktop");
    for invalid in [
        "[Desktop Entry]\nType=Link\nName=Foo\nExec=foo",
        "[Desktop Entry]\nType=Application\nName=Foo\n[Other]\nExec=foo",
        "[Flatpak Ref]\nName=org.example.Secret",
        "[Flatpak Ref]\nName=foo\nUrl=https://example.invalid",
        "[Flatpak Ref]\nName=org.example.Secret\nUrl=not-a-location",
        "[Flatpak Ref]\nName=org.example.Secret\nUrl=https://",
        "[Flatpak Ref]\nName=-.-.-\nUrl=https://example.invalid",
        "[Flatpak Repo]\nName=org.example.Secret\nUrl=https://example.invalid",
        "[Desktop Entry]\nType=Application\nName=Foo\nExec=x\0",
        &format!("{REFERENCE}IsRuntime=true\n"),
        &format!("{DESKTOP}Type=Application\n"),
    ] {
        assert_eq!(detect(invalid.as_bytes()), None);
    }
}

#[test]
fn planner_is_closed_and_conditional() {
    let catalog = catalog();
    for &format in FORMATS {
        for &arch in ARCHES {
            if format == "unknown" && arch != "unknown" {
                assert!(plan(format, arch).is_err());
                continue;
            }
            let result = plan(format, arch).unwrap();
            assert_eq!(result["policy"], catalog["policy"]);
            for provider in result["candidates"].as_array().unwrap() {
                assert!(catalog["providers"][provider.as_str().unwrap()].is_string());
            }
        }
    }
    assert_eq!(plan("EXE", "AMD64"), plan("pe", "x86_64"));
    assert_eq!(plan("elf", "aarch64"), plan("elf", "arm64"));
    assert_eq!(plan("elf", "i386"), plan("elf", "x86"));
    assert_eq!(
        plan("pe", "arm64").unwrap()["candidates"],
        json!(["windows-arm", "remote-machine"])
    );
    assert_eq!(
        plan("elf", "arm64").unwrap()["candidates"],
        json!(["linux-arm64", "remote-machine"])
    );
    assert_eq!(plan("pe", "unknown").unwrap()["candidates"], json!([]));
    assert_eq!(plan("unknown", "unknown").unwrap()["candidates"], json!([]));
    for err in [plan("private-name", "x86"), plan("pe", "private-name")] {
        assert!(!err.unwrap_err().contains("private-name"));
    }
}

#[test]
fn directx_hints_only_use_complete_mapped_imports() {
    let base = Path::new("target/qa-app-runtime");
    fs::create_dir_all(base).unwrap();
    let dir = tempfile::tempdir_in(base).unwrap();
    let path = dir.path().join("private-name.exe");
    let check = |pe: &[u8], expected: &str| {
        fs::write(&path, pe).unwrap();
        let value = directx(&path).unwrap();
        assert_eq!(value["directx_imports"], expected);
        assert_eq!(value["executed"], false);
        assert!(!value.to_string().contains("private"));
    };
    let mut pe = windows(0x8664, 0x20b);
    // A raw section past the normal header-only inspection budget.
    let raw = HEADER_LIMIT + 512;
    pe.resize(raw + 512, 0);
    put32(&mut pe, 152 + 108, 16);
    for (i, n) in [512, 0x3000, 512, raw as u32].into_iter().enumerate() {
        put32(&mut pe, 392 + 8 + 4 * i, n);
    }
    pe[raw + 200..raw + 210].copy_from_slice(b"D3D12.dll\0");
    pe[raw + 210..raw + 220].copy_from_slice(b"d3d11.DLL\0");
    check(&pe, "unknown");
    // API names elsewhere in the image do not count.
    put32(&mut pe, 152 + 120, 0x3000);
    put32(&mut pe, 152 + 124, 40);
    put32(&mut pe, raw + 12, 0x3000 + 200);
    check(&pe, "dx12");
    assert!(inspect(&path).unwrap().get("directx_imports").is_none());
    put32(&mut pe, 152 + 216, 0x3040);
    put32(&mut pe, 152 + 220, 64);
    put32(&mut pe, raw + 64, 1);
    put32(&mut pe, raw + 68, 0x3000 + 210);
    check(&pe, "both");
    put32(&mut pe, raw + 12, 0x3000 + 210);
    check(&pe, "dx11");
    pe[raw + 200..raw + 210].copy_from_slice(b"DComp.dll\0");
    pe[raw + 210..raw + 219].copy_from_slice(b"sDl3.DlL\0");
    put32(&mut pe, raw + 12, 0x3000 + 200);
    check(&pe, "unknown");
    assert_eq!(
        directx(&path).unwrap()["import_hints"],
        json!({"dcomp":true,"sdl2":false,"sdl3":true})
    );
    // Do not guess just from a valid prefix of a malformed directory.
    put32(&mut pe, raw + 68, 0x31ff);
    check(&pe, "unknown");
    assert_eq!(
        directx(&path).unwrap()["import_hints"],
        json!({"dcomp":false,"sdl2":false,"sdl3":false})
    );
    pe[raw + 200..raw + 210].copy_from_slice(b"D3D12.dll\0");
    put32(&mut pe, raw + 68, u32::MAX);
    check(&pe, "unknown");
    put32(&mut pe, 152 + 124, 20);
    check(&pe, "unknown");
    fs::write(&path, windows(0xaa64, 0x20b)).unwrap();
    assert!(directx(&path).is_err());
}

#[test]
fn local_inspection_is_bounded_redacted_and_read_only() {
    let scratch = Path::new("target/qa-app-runtime");
    fs::create_dir_all(scratch).unwrap();
    let dir = scratch.join(format!("private-fixtures-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("private-path.msi");
    let error = inspect(&input).unwrap_err();
    assert!(!error.contains("private"));
    assert!(inspect(&dir).is_err());
    fs::write(&input, DESKTOP).unwrap();
    let result = inspect(&input).unwrap();
    assert_eq!(result["format"], "desktop");
    assert_eq!(result["arch"], "unknown");
    for secret in ["private", "PrivateTitle", "Secret", "Exec", "flatpak run"] {
        assert!(!result.to_string().contains(secret));
    }
    assert_eq!(fs::read_to_string(&input).unwrap(), DESKTOP);
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let link = dir.join("link");
        symlink(input.file_name().unwrap(), &link).unwrap();
        assert_eq!(inspect(&link).unwrap_err(), INVALID_FILE);
        fs::remove_file(&link).unwrap();
        symlink(".", &link).unwrap();
        assert_eq!(
            inspect(&link.join("private-path.msi")).unwrap_err(),
            INVALID_FILE
        );
        fs::remove_file(&link).unwrap();
        assert_eq!(inspect(Path::new("/dev/null")).unwrap_err(), INVALID_FILE);
    }
    let mut large = windows(0x8664, 0x20b);
    put32(&mut large, 60, HEADER_LIMIT as u32);
    large.resize(HEADER_LIMIT, 0);
    large.extend_from_slice(&windows(0x8664, 0x20b)[128..]);
    fs::write(&input, large).unwrap();
    assert_eq!(inspect(&input).unwrap()["format"], "unknown");
    fs::write(&input, windows(0x8664, 0x20b)).unwrap();
    let file = inspect(&input).unwrap();
    assert_eq!(file["format"], "pe");
    assert_eq!(file["arch"], "x86_64");
    fs::remove_file(&input).unwrap();
    fs::remove_dir(&dir).unwrap();
}
