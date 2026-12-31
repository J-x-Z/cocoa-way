//! A reviewed, compiled-in installation list is the only source of names and pins.
use super::{
    BAD_PATH, Layout, MAX_BYTES, MAX_FILES, Package, arguments, check_tree, checkpoint, pack_files,
    require, safe_component, valid_part,
};
use serde::de::{Error, MapAccess, Visitor};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path};

const INVALID: &str = "Invalid bundled Windows application catalog.";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FilePin {
    pub(super) bytes: u64,
    pub(super) sha256: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Book {
    pub(super) entry: String,
    pub(super) cwd: String,
    #[serde(deserialize_with = "files")]
    pub(super) files: BTreeMap<String, FilePin>,
}

// A derived BTreeMap would silently overwrite duplicate JSON keys.
fn files<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<BTreeMap<String, FilePin>, D::Error> {
    struct Files;
    impl<'de> Visitor<'de> for Files {
        type Value = BTreeMap<String, FilePin>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a file inventory")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut files = BTreeMap::new();
            while let Some((name, pin)) = map.next_entry()? {
                if files.len() >= MAX_FILES || files.insert(name, pin).is_some() {
                    return Err(M::Error::custom(INVALID));
                }
            }
            Ok(files)
        }
    }
    input.deserialize_map(Files)
}

pub(super) fn binary(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("dll"))
}

fn valid_name(name: &str) -> bool {
    if !(1..=180).contains(&name.len()) || name.split('/').count() > 12 {
        return false;
    }
    let mut parts = name.rsplit('/');
    let leaf = parts.next().unwrap();
    parts.all(valid_part)
        && if binary(leaf) {
            safe_component(leaf)
                && !leaf.eq_ignore_ascii_case("dxgi.dll")
                && !leaf.eq_ignore_ascii_case("d3d11.dll")
        } else {
            // The bundled launcher also contains scripts. Only a compile-time
            // catalog pins those exact bytes on both sides of the VM boundary.
            valid_part(leaf)
                || (safe_component(leaf) && (leaf.ends_with(".js") || leaf.ends_with(".bat")))
        }
}

fn parse(text: &str) -> io::Result<Book> {
    // Serde accepts positional arrays for structs. Neither this schema nor
    // its filename alphabet admits '[' anywhere, including in a file pin.
    require(
        text.len() <= 1 << 20 && text.is_ascii() && !text.contains('['),
        INVALID,
    )?;
    let book: Book = serde_json::from_str(text).map_err(|_| io::Error::other(INVALID))?;
    require(
        book.entry.to_ascii_lowercase().ends_with(".exe")
            && book
                .files
                .get(&book.entry)
                .is_some_and(|pin| pin.bytes >= 256),
        INVALID,
    )?;
    let mut total = 0;
    for (name, pin) in &book.files {
        require(valid_name(name), BAD_PATH)?;
        require(
            pin.bytes <= MAX_BYTES - total
                && pin.sha256.len() == 64
                && pin
                    .sha256
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            INVALID,
        )?;
        total += pin.bytes;
    }
    Ok(book)
}

pub(super) fn assemble(
    scratch: &Path,
    root: &Path,
    text: &str,
    argv: &[String],
    active: impl Fn() -> bool,
    report: impl Fn(super::PackProgress),
) -> io::Result<Package> {
    checkpoint(&active)?;
    arguments(argv)?;
    require(
        !root.as_os_str().is_empty() && !root.components().any(|part| part == Component::ParentDir),
        BAD_PATH,
    )?;
    let book = parse(text)?;
    let names: BTreeSet<_> = book.files.keys().map(String::as_str).collect();
    check_tree(&names, &book.cwd)?;
    pack_files(
        scratch,
        root,
        Layout::Catalog(&book),
        names,
        argv,
        |_, _| true,
        active,
        report,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_session::windows_payload::{pack, pack_catalog};
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::fs;
    use std::io::Read;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, symlink};

    fn pe32() -> [u8; 512] {
        let mut pe = [0; 512];
        pe[..2].copy_from_slice(b"MZ");
        pe[60] = 64;
        pe[64..71].copy_from_slice(b"PE\0\0L\x01\x01");
        pe[84..90].copy_from_slice(b"\xe0\0\x02\x01\x0b\x01");
        pe[156] = 2;
        pe
    }

    fn pin(data: &[u8]) -> serde_json::Value {
        json!({"bytes": data.len(), "sha256": format!("{:x}", Sha256::digest(data))})
    }

    #[test]
    fn bundled_install_passes_the_catalog_only() {
        let book = parse(include_str!(
            "../../../native/guest/proton/catalog/heaven-4.0.json"
        ))
        .unwrap();
        let names = book.files.keys().map(String::as_str).collect();
        check_tree(&names, &book.cwd).unwrap();
        for script in ["heaven.bat", "data/launcher/js/browser.js"] {
            assert!(book.files.contains_key(script));
            assert!(!super::super::valid_path(script));
        }
    }

    #[test]
    fn catalog_is_closed_and_unambiguous() {
        let image = pin(&pe32());
        let row = format!(r#""bin/Run.exe":{image}"#);
        let book = format!(r#"{{"files":{{{row}}},"entry":"bin/Run.exe","cwd":"bin"}}"#);
        assert!(parse(&book).is_ok());
        for bad in [
            book.replace(&row, &format!("{row},{row}")),
            book.replace("\"entry\":", "\"entry\":\"bin/Run.exe\",\"entry\":"),
            book.replace("\"cwd\":", "\"extra\":true,\"cwd\":"),
            book.replace("\"bytes\":", "\"extra\":0,\"bytes\":"),
            book.replace("512", "536870913"),
            book.replace("\"sha256\":\"", "\"sha256\":\"X"),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
        for bad in [
            "/ABS",
            "../file",
            "bin//part",
            "bin/./a",
            "x/NUL.txt",
            "bad.",
            "bin/dXgI.DLL",
            "D3D11.dll",
            "Dxvk.conf",
            "bin/wine",
            "tools.dll/ok",
            "a.exe.local",
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
        for other in ["bin/run.EXE", "BIN/tool.dll", "bin"] {
            assert!(check_tree(&BTreeSet::from(["bin/Run.exe", other]), "bin").is_err());
        }
        assert!(check_tree(&BTreeSet::from(["bin/Run.exe"]), "other").is_err());
    }

    #[test]
    fn catalog_packs_only_pinned_pe32_tree_and_reclaims_failures() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
        fs::create_dir_all(&base).unwrap();
        let tmp = tempfile::tempdir_in(base).unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let scratch = root.join("scratch");
        fs::DirBuilder::new().mode(0o700).create(&scratch).unwrap();
        fs::create_dir(root.join("bin")).unwrap();
        let exe = root.join("bin/Run.exe");
        let pe = pe32();
        fs::write(&exe, pe).unwrap();
        fs::write(root.join("unused.exe"), b"not selected").unwrap();
        fs::write(root.join("catalog.json"), b"not an authority").unwrap();
        let data = root.join("asset.dat");
        fs::write(&data, b"abc").unwrap();
        for name in ["bin/Helper.DLL", "tool.exe"] {
            fs::write(root.join(name), b"MZ").unwrap();
            fs::set_permissions(root.join(name), fs::Permissions::from_mode(0o700)).unwrap();
        }
        let files = json!({
            "asset.dat":pin(b"abc"), "bin/Helper.DLL":pin(b"MZ"),
            "bin/Run.exe":pin(&pe), "tool.exe":pin(b"MZ")
        });
        let book = format!(r#"{{"files":{files},"entry":"bin/Run.exe","cwd":"bin"}}"#);
        let argv = ["two words".to_owned(), r#"$;"\"#.to_owned()];
        let run = || pack_catalog(&scratch, &root, &book, &argv, || true, |_| {});
        let mut package = run().unwrap();
        assert_eq!(package.input.metadata().unwrap().nlink(), 0);
        let mut wire = Vec::new();
        package.input.read_to_end(&mut wire).unwrap();
        let doc = format!(
            "{{\"argv\":{},\"backend\":\"d3d11-wow64-dxvk26\",\"cwd\":\"bin\",\"entry\":\"bin/Run.exe\",\"files\":{files},\"version\":1}}\n",
            json!(argv)
        );
        assert_eq!(&wire[..4], b"CWA1");
        assert_eq!(&wire[4..8], &(doc.len() as u32).to_le_bytes());
        assert_eq!(
            &wire[8..72],
            format!("{:x}", Sha256::digest(&doc)).as_bytes()
        );
        let (raw, body) = wire[72..].split_at(doc.len());
        assert_eq!(raw, doc.as_bytes());
        assert_eq!(body, [b"abcMZ".as_slice(), &pe, b"MZ"].concat());
        assert_eq!(package.bytes, wire.len() as u64);
        assert_eq!(package.sha256, format!("{:x}", Sha256::digest(&wire)));
        drop(package);

        assert!(
            pack(
                &scratch,
                false,
                false,
                &exe,
                &[],
                &[],
                |_, _| true,
                || true,
                |_| {}
            )
            .is_err()
        );
        assert!(pack_catalog(&scratch, &root, &book, &[], || false, |_| {}).is_err());
        for bad in [b"abd".as_slice(), b"ab"] {
            fs::write(&data, bad).unwrap();
            assert!(run().is_err());
        }
        fs::write(&data, b"MZ!").unwrap();
        let disguised = book.replace(&pin(b"abc").to_string(), &pin(b"MZ!").to_string());
        assert!(pack_catalog(&scratch, &root, &disguised, &argv, || true, |_| {}).is_err());
        fs::write(&data, b"abc").unwrap();
        fs::set_permissions(&data, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(run().is_err());
        fs::set_permissions(&data, fs::Permissions::from_mode(0o600)).unwrap();
        for (index, value) in [(68, 0x64), (87, 0x11), (87, 0x21), (89, 2), (156, 1)] {
            let mut bad = pe;
            bad[index] = value;
            fs::write(&exe, bad).unwrap();
            let mut changed = files.clone();
            changed["bin/Run.exe"] = pin(&bad);
            let invalid = book.replace(&files.to_string(), &changed.to_string());
            assert!(pack_catalog(&scratch, &root, &invalid, &argv, || true, |_| {}).is_err());
        }
        fs::write(&exe, pe).unwrap();
        fs::rename(root.join("bin"), root.join("moved")).unwrap();
        symlink("moved", root.join("bin")).unwrap();
        assert!(run().is_err());
        assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
    }
}
