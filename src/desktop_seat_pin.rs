//! CLI only. Compare a proposed development bundle, never run it or follow
//! paths supplied by its manifests. A caller-selected hash is not authority.
use crate::app_runtime::regular_file;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};

const INDEX: &str = "73bcfbfb60573a830e0ad3e9bf271b07970ef84a0017fda3fa93639abf447abb";
const PROFILE: &str = "858fd23c29bb11cd5360ced054fb622b82ec8eb112036566a39f0e6e698a9332";
const LAUNCHER: &str = "e31662f2c9fa6410919f7d2117023648b59b98fadfc6358fef77107798a4c9d6";
const OPERATOR: &str = "5edb59a533b75179445c7024d4ede6af4513ce0031effcb01ae8cd757fb016e3";
const VIEWER: &str = "a47aa376b626bf36753cb279fab2b4783026ec5ab9aa6c2e1d33a915f0e85128";
const BAD: &str = "Desktop seat: missing, changed or incompatible development files.";
type Check<T> = Result<T, &'static str>;

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn pin(s: &str) -> Check<&str> {
    if s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        Ok(s)
    } else {
        Err("Expected a lowercase SHA-256 digest.")
    }
}

fn checked(dir: &Path, name: &str, expected: &str, max: u64) -> Check<Vec<u8>> {
    pin(expected)?;
    let file = regular_file(&dir.join(name)).map_err(|_| BAD)?;
    let before = file.metadata().map_err(|_| BAD)?;
    #[cfg(unix)]
    if std::os::unix::fs::MetadataExt::nlink(&before) != 1 {
        return Err(BAD);
    }
    if !(1..=max).contains(&before.len()) {
        return Err(BAD);
    }
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BAD)?;
    if bytes.len() as u64 != before.len() || sha(&bytes) != expected {
        return Err(BAD);
    }
    Ok(bytes)
}

fn canonical(doc: &Value, pretty: bool) -> Check<Vec<u8>> {
    let mut bytes = if pretty {
        serde_json::to_vec_pretty(doc)
    } else {
        serde_json::to_vec(doc)
    }
    .map_err(|_| BAD)?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn record(raw: &[u8], schema: &str) -> Check<Value> {
    let doc: Value = serde_json::from_slice(raw).map_err(|_| BAD)?;
    // The fixed v1 producer writes sorted, compact JSON with a single LF.
    // Exact round trip rejects duplicate keys and ambiguous encodings.
    if doc["schema"] != schema
        || doc["development"] != true
        || doc["release"] != false
        || canonical(&doc, false)? != raw
    {
        return Err(BAD);
    }
    Ok(doc)
}

fn stage_hash(bundle: &Value, index: &[u8]) -> Check<String> {
    let rows: Vec<_> = std::str::from_utf8(index)
        .map_err(|_| BAD)?
        .lines()
        .collect();
    let stage = bundle["stage"].as_object().ok_or(BAD)?;
    if rows.len() != 142 || bundle["index"]["rows"] != json!(rows) || stage.len() != 58 {
        return Err(BAD);
    }
    let mut manifest = String::new();
    for (name, id) in stage {
        let i = usize::try_from(id.as_u64().ok_or(BAD)?).map_err(|_| BAD)?;
        let hash = rows
            .get(i)
            .and_then(|row| row.split_once(' '))
            .ok_or(BAD)?
            .0;
        manifest.push_str(&format!("{hash}  {name}\n"));
    }
    Ok(sha(manifest.as_bytes()))
}

// Read only names from our own fixed index and never follow paths from a receipt.
// Missing input is a diagnostic result, not permission to run a partial kit.
pub(crate) fn inspect(dir: &Path) -> Check<Value> {
    if !dir.is_absolute()
        || dir
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err("Choose the absolute path to the developer kit parent.");
    }
    let mut issues = Vec::new();
    let mut matched = 0;
    let mut probe = |name: &str, expected: &str, max, executable| {
        let bytes = checked(dir, name, expected, max).and_then(|bytes| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let mode = std::fs::symlink_metadata(dir.join(name))
                    .map_err(|_| BAD)?
                    .mode();
                if (mode & 0o111 != 0) != executable || mode & 0o7022 != 0 {
                    return Err(BAD);
                }
            }
            Ok(bytes)
        });
        match bytes {
            Ok(contents) => {
                matched += 1;
                Some(contents)
            }
            Err(_) => {
                issues.push(name.to_owned());
                None
            }
        }
    };
    let _ = probe("seat-xml/operate.py", LAUNCHER, 8 << 10, false);
    let _ = probe("seat-xml/fixed.py", OPERATOR, 64 << 10, false);
    if let Some(index) = probe("seat-intent/candidate.sha256", INDEX, 32 << 10, false) {
        let rows = std::str::from_utf8(&index).map_err(|_| BAD)?;
        for line in rows.lines() {
            let mut row = line.splitn(4, ' ');
            let (Some(hash), Some(size), Some(exe), Some(rel)) =
                (row.next(), row.next(), row.next(), row.next())
            else {
                return Err(BAD);
            };
            let Some((_, local)) = rel.split_once("/panel-lab/") else {
                continue;
            };
            let cap = size.parse::<u64>().map_err(|_| BAD)?.min(4 << 20);
            let _ = probe(local, hash, cap, exe == "1");
        }
    }

    // Do not infer an independent digest from the selected kit itself.
    let state = |name: &str| {
        if name.contains("/vz/") {
            match std::fs::symlink_metadata(dir.join("seat-xml/vz")) {
                Ok(m) if m.is_dir() => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return "missing",
                _ => return "unreadable_or_linked",
            }
        }
        let path = dir.join(name);
        match regular_file(&path) {
            Ok(_) => "present",
            Err(_)
                if std::fs::symlink_metadata(&path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                "missing"
            }
            Err(_) => "unreadable_or_linked",
        }
    };
    let mut generated = json!(null);
    let next = if matched != 28 || !issues.is_empty() {
        if matched == 0 {
            "select_kit_parent"
        } else {
            "restore_inputs"
        }
    } else {
        let helper = state("seat-xml/vz/panel-vz");
        let build = state("seat-xml/built.json");
        let seal = state("seat-xml/bundle.json");
        generated = json!({"helper":helper, "build":build, "bundle":seal});
        match (helper, build, seal) {
            ("missing", "missing", "missing")
                if std::fs::symlink_metadata(dir.join("seat-xml/vz"))
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                "obtain_owner_build"
            }
            ("present", "present", "missing") => "obtain_owner_seal",
            ("present", "present", "present") => "verify_independent_pin",
            _ => "review_partial_build",
        }
    };
    Ok(json!({
        "next":next, "matched":matched, "local_inputs":28, "missing_or_changed":issues,
        "generated_presence_only":generated,
        "not_checked":["independent_digest","external_inputs","signatures","system","guest"],
        "execution":"none", "trust_established":false, "launch":null, "available":null
    }))
}

#[test]
fn desktop_seat_inspect_reports_absence_without_discovery() {
    assert!(inspect(Path::new("..")).is_err());
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let result = inspect(&dir).unwrap();
    assert_eq!(result["next"], "select_kit_parent");
    assert_eq!(result["matched"], 0);
    assert!(result["generated_presence_only"].is_null());
    assert_eq!(result["trust_established"], false);
    assert!(result["available"].is_null());
    assert!(!result.to_string().contains(dir.to_str().unwrap()));
}

pub(crate) fn verify(dir: &Path, expected: &str) -> Check<Value> {
    if dir.as_os_str().is_empty() {
        return Err(BAD);
    }
    let doc = record(
        &checked(dir, "seat-xml/bundle.json", expected, 128 << 10)?,
        "cw.fixed.bundle.1",
    )?;
    let built_pin = doc["built_sha256"].as_str().ok_or(BAD)?;
    let build = record(
        &checked(dir, "seat-xml/built.json", built_pin, 16 << 10)?,
        "cw.fixed.build.1",
    )?;
    let index = checked(dir, "seat-intent/candidate.sha256", INDEX, 32 << 10)?;
    let helper = pin(doc["helper_sha256"].as_str().ok_or(BAD)?)?;
    let profile = &doc["profile"];
    let root = &doc["root"];
    pin(root["sha256"].as_str().ok_or(BAD)?)?;
    if doc["stock"] != PROFILE
        || build["stock"] != PROFILE
        || sha(&canonical(profile, true)?) != PROFILE
        || doc["python"]["loaded"]
            .as_object()
            .is_none_or(|files| files.is_empty())
        || build["runtime"] != sha(&canonical(&doc["python"], false)?)
        || doc["index"]["sha256"] != INDEX
        || build["index"] != INDEX
        || profile["stage"] != stage_hash(&doc, &index)?
        || root["read_only"] != true
        || root["identity"] != profile["base"]
        || root["bytes"] != profile["base"][2]
        || doc["kernel"]["sha256"] != profile["kernel"]
        || doc["ramfs"]["final_sha256"] != profile["initrd"]
        || build["sources"]["operate.py"] != LAUNCHER
        || build["sources"]["fixed.py"] != OPERATOR
        || build["viewer"]["sha256"] != VIEWER
        || doc["viewer_sha256"] != VIEWER
        || build["helper"]["sha256"] != helper
        || build["helper"]["entitlements"] != json!({"com.apple.security.virtualization": true})
        || build["viewer"]["entitlements"] != json!({})
    {
        return Err(BAD);
    }
    for (name, hash, limit) in [
        ("seat-xml/operate.py", LAUNCHER, 8 << 10),
        ("seat-xml/fixed.py", OPERATOR, 64 << 10),
        ("desktop-seat/seat-viewer", VIEWER, 4 << 20),
        ("seat-xml/vz/panel-vz", helper, 4 << 20),
    ] {
        checked(dir, name, hash, limit)?;
    }
    Ok(json!({
        "status":"content_match_only", "reference":"caller_supplied_bundle_sha256",
        "trust_established":false, "external_volume_verified":false,
        "checked":["bundle","build_record","index","launcher","operator","viewer","helper"],
        "not_checked":["signatures","root_disk","kernel","initrd","stage_payloads","runtime_files"],
        "execution":"none", "launch":null, "available":null, "release_approved":false
    }))
}

#[test]
fn desktop_seat_pin_requires_exact_bytes() {
    assert!(pin(&"a".repeat(64)).is_ok());
    for bad in [
        "A".repeat(64),
        "0".repeat(63),
        "f".repeat(65),
        "x".repeat(64),
    ] {
        assert!(pin(&bad).is_err());
    }
    assert!(verify(Path::new(""), &"a".repeat(64)).is_err());
    let doc = json!({"schema":"test","development":true,"release":false});
    let bytes = canonical(&doc, false).unwrap();
    assert_eq!(record(&bytes, "test").unwrap(), doc);
    assert!(record(&bytes, "other").is_err());
    assert!(record(&bytes[..bytes.len() - 1], "test").is_err());
    assert!(
        record(
            b"{\"development\":true,\"release\":true,\"release\":false,\"schema\":\"test\"}\n",
            "test"
        )
        .is_err()
    );
}

#[test]
fn desktop_seat_stage_indices_are_not_file_paths() {
    let rows: Vec<_> = (0..142).map(|n| format!("{n:064x} 1 0 unused")).collect();
    let index = rows.join("\n");
    let mut doc = json!({"index":{"rows":rows},"stage":{}});
    let mut expected = String::new();
    for i in 0..58 {
        let name = format!("asset-{i:02}");
        doc["stage"][name.as_str()] = json!(i);
        expected.push_str(&format!("{i:064x}  {name}\n"));
    }
    assert_eq!(
        stage_hash(&doc, index.as_bytes()).unwrap(),
        sha(expected.as_bytes())
    );
    for bad in [json!(142), json!(-1), json!("file")] {
        doc["stage"]["asset-00"] = bad;
        assert!(stage_hash(&doc, index.as_bytes()).is_err());
    }
}

#[cfg(test)]
#[test]
fn desktop_seat_read_only_smoke() {
    // Compare an existing inert input with its compile-time snapshot, never a live kit.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let sample = include_bytes!("../Cargo.toml");
    let expected = sha(sample);
    let n = sample.len() as u64;
    assert_eq!(
        checked(dir, "Cargo.toml", &expected, n).unwrap().as_slice(),
        &sample[..]
    );
    assert!(checked(dir, "Cargo.toml", &expected, n - 1).is_err());
    assert!(checked(dir, "Cargo.toml", &sha(b"mismatch"), n).is_err());
}
