//! Presentation only. Never use the bundle version for stable update checks.
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2_foundation::{NSBundle, NSDictionary, NSString};
use std::sync::OnceLock;

pub(super) const BASELINE: &str = env!("CARGO_PKG_VERSION");
pub(super) const VERSION: &str = "3.0.0";
pub(super) const LABEL: &str = concat!(
    "Cocoa-Way 3.0 Developer Preview (baseline ",
    env!("CARGO_PKG_VERSION"),
    ")"
);

pub(super) fn is_preview() -> bool {
    static PREVIEW: OnceLock<bool> = OnceLock::new();
    *PREVIEW.get_or_init(|| {
        // Same build pairing as startup, plus the actual enclosing app's
        // unlocalized metadata. A loose helper must not claim a bundle version.
        (cfg!(feature = "vm-preview") || crate::game_preview::library::paired_dir().is_some())
            && objc2::rc::autoreleasepool(|_| {
                NSBundle::mainBundle()
                    .infoDictionary()
                    .is_some_and(|info| matches_bundle(&info))
            })
    })
}

fn matches_bundle(info: &NSDictionary<NSString, AnyObject>) -> bool {
    [
        ("CFBundleIdentifier", "com.jxz.cocoa-way.preview"),
        ("CFBundleExecutable", "cocoa-way"),
        ("CFBundleShortVersionString", VERSION),
        ("CFBundleVersion", VERSION),
    ]
    .iter()
    .all(|(key, expected)| {
        info.get(&NSString::from_str(key))
            .is_some_and(|value| NSString::from_str(expected).isEqual(value))
    })
}

#[cfg(test)]
#[test]
fn preview_identity_requires_matching_bundle_metadata() {
    use objc2::rc::Retained;
    use objc2_foundation::ns_string;
    let matches = |id: &str, version: &str| {
        let values = [id, "cocoa-way", version, "3.0.0"]
            .into_iter()
            .map(|s| Retained::into_super(Retained::into_super(NSString::from_str(s))))
            .collect();
        let info = NSDictionary::from_vec(
            &[
                ns_string!("CFBundleIdentifier"),
                ns_string!("CFBundleExecutable"),
                ns_string!("CFBundleShortVersionString"),
                ns_string!("CFBundleVersion"),
            ],
            values,
        );
        matches_bundle(&info)
    };
    let preview = "com.jxz.cocoa-way.preview";
    assert!(matches(preview, "3.0.0"));
    assert!(!matches("com.jxz.cocoa-way", "3.0.0"));
    assert!(!matches(preview, "2.1.6"));
}
