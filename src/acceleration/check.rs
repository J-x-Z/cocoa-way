//! Offline file verification is deliberately confined to the local CLI.
use std::io::Read;
use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    acceleration::{D9_BUILD, pins},
    app_runtime::regular_file,
};

fn bytes(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    regular_file(path)?
        .take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|_| "Cannot read SDK file.")?;
    if out.len() as u64 > limit {
        return Err("SDK file exceeds size limit.".into());
    }
    Ok(out)
}

fn d9_graphics(table: &Value, manifest_hash: &str) -> Result<Value, String> {
    let bundle = &table["host-bundles"][D9_BUILD];
    if bundle["manifest"] != manifest_hash {
        return Err("Bundle manifest does not match D9.".into());
    }
    // A D9 root must not admit a standalone graphics SDK (or vice versa).
    Ok(json!({
        "abi":table["graphics"]["abi"], "arch":table["graphics"]["arch"],
        "manifests":{(D9_BUILD):bundle["graphics"]},
    }))
}

pub fn verify(component: &str, dir: &Path) -> Result<Value, String> {
    let table = pins();
    let graphics;
    let (package, dir) = match component {
        "graphics-d9" => {
            let data = bytes(&dir.join("manifest.json"), 64 << 20)?;
            graphics = d9_graphics(&table, &format!("{:x}", Sha256::digest(&data)))?;
            (&graphics, dir.join("graphics"))
        }
        "systems" | "graphics" | "surface" | "queue" => (&table[component], dir.to_owned()),
        _ => return Err("Select systems, graphics, graphics-d9, surface or queue.".into()),
    };
    let (build, files, limit) = if component == "queue" {
        (
            package["rev"].as_str().ok_or("Missing queue revision.")?,
            package["files"].clone(),
            8 << 20,
        )
    } else {
        let data = bytes(&dir.join("sdk.json"), 128 << 10)?;
        let hash = format!("{:x}", Sha256::digest(&data));
        let build = package["manifests"]
            .as_object()
            .and_then(|m| {
                m.iter()
                    .find(|(_, pin)| **pin == hash)
                    .map(|(id, _)| id.as_str())
            })
            .ok_or("SDK manifest does not match a pinned build.")?;
        // File names and digests must come from the same bytes checked above.
        let mut manifest: Value =
            serde_json::from_slice(&data).map_err(|_| "Invalid SDK manifest.")?;
        let compatible = if component == "surface" {
            match manifest["schema"].as_str() {
                Some("aether.surface.pin.v1") => {
                    manifest["platform"] == package["platform"]
                        && manifest["commit"]
                            .as_str()
                            .is_some_and(|id| id.starts_with(build))
                }
                // The full SDK omits the commit. The digest above identifies
                // the exact build rather than a user-selected directory name.
                Some("aether.surface.sdk.v1") => {
                    manifest["system"] == "Darwin"
                        && manifest["arch"] == "aarch64"
                        && manifest["target"] == "native"
                }
                _ => false,
            }
        } else {
            manifest["system"] == "Darwin" && manifest["arch"] == package["arch"]
        };
        if !compatible || manifest["abi"] != package["abi"] {
            return Err("Incompatible SDK ABI or platform.".into());
        }
        (build, manifest["files"].take(), 64 << 20)
    };
    let files = files
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or("Empty SDK file list.")?;
    for (name, expected) in files {
        let data = bytes(&dir.join(name), limit)?;
        if *expected != format!("{:x}", Sha256::digest(&data)) {
            return Err(format!("SDK payload mismatch: {name}"));
        }
    }
    let verification = if component == "graphics-d9" {
        "D9 bundle manifest and graphics SDK only"
    } else {
        "pinned content only"
    };
    Ok(
        json!({"component":component, "build":build, "abi":package["abi"], "verified_files":files.len(),
              "host":"macOS arm64", "verification":verification,
              "execution":"none", "product_backend_changed":false}),
    )
}

#[test]
fn acceleration_check_d9_requires_the_matching_pair() {
    let table = pins();
    let bundles = &table["host-bundles"];
    assert!(d9_graphics(&table, bundles["38887b5"]["manifest"].as_str().unwrap()).is_err());
    let d9 = &bundles["83fd9e4"];
    let package = d9_graphics(&table, d9["manifest"].as_str().unwrap()).unwrap();
    assert_eq!(package["manifests"], json!({"83fd9e4":d9["graphics"]}));
    assert!(table["graphics"]["manifests"].get("83fd9e4").is_none());
}
