//! Opt-out stable-release checks for the primary Cocoa-Way status menu.
//! Only version numbers cross into AppKit. Never install or run release assets.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, msg_send_id};
use objc2_foundation::NSString;
use serde::Deserialize;

use crate::apple_runtime::{Version, parse_version, version_text};
use crate::event_loop_signal::Sender;
use crate::messages::CompositorMessage;

pub(crate) mod controls;

const ENDPOINT: &str = "https://api.github.com/repos/J-x-Z/cocoa-way/releases/latest";
const DISABLED: &str = "appUpdateChecksDisabled";
const SKIPPED: &str = "appUpdateSkippedVersion";
const CACHE: &str = "appUpdateLastRelease";
const CACHE_SECONDS: u64 = 12 * 60 * 60;
const MAX_BYTES: usize = 256 * 1024;
static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

fn stable_release(bytes: &[u8]) -> Option<Version> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let release: Release = serde_json::from_slice(bytes).ok()?;
    if release.draft || release.prerelease {
        return None;
    }
    stable_number(release.tag_name.strip_prefix('v')?)
}

fn stable_number(text: &str) -> Option<Version> {
    let version = parse_version(text)?;
    (text == version_text(version)).then_some(version)
}

pub(crate) fn release_page(version: Version) -> String {
    // Do not follow a URL provided by the response or the local preference file.
    format!(
        "https://github.com/J-x-Z/cocoa-way/releases/tag/v{}",
        version_text(version)
    )
}

fn fetch() -> Option<Version> {
    // Disable user curl configuration, including implicit credentials, files
    // and redirects. The API URL is constant and needs no GitHub account.
    let mut command = Command::new("/usr/bin/curl");
    command.args([
        "--disable",
        "--silent",
        "--fail",
        "--proto",
        "=https",
        "--connect-timeout",
        "3",
        "--max-time",
        "7",
        "--max-filesize",
        &MAX_BYTES.to_string(),
        "--user-agent",
        "Cocoa-Way",
        "--header",
        "Accept: application/vnd.github+json",
        ENDPOINT,
    ]);
    let out = crate::runtime_commands::capture(command, Duration::from_secs(8)).ok()?;
    if !out.status.success() {
        return None;
    }
    stable_release(&out.stdout)
}

fn now() -> Option<u64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}

fn read(defaults: &AnyObject, key: &str) -> Option<String> {
    let value: Option<Retained<NSString>> =
        unsafe { msg_send_id![defaults, stringForKey: &*NSString::from_str(key)] };
    value.map(|s| s.to_string())
}

fn write(defaults: &AnyObject, key: &str, value: &str) {
    unsafe {
        let _: () = msg_send![defaults, setObject: &*NSString::from_str(value)
            forKey: &*NSString::from_str(key)];
    }
}

fn cached(defaults: &AnyObject, now: u64) -> Option<Version> {
    let entry = read(defaults, CACHE)?;
    let (checked, version) = entry.split_once(':')?;
    let age = now.checked_sub(checked.parse().ok()?)?;
    if age >= CACHE_SECONDS {
        return None;
    }
    stable_number(version)
}

fn is_enabled(defaults: &AnyObject) -> bool {
    let disabled: bool = unsafe { msg_send![defaults, boolForKey: &*NSString::from_str(DISABLED)] };
    !disabled
}

// The preference domain is shared. Keep preview builds out of stable update
// reads and writes alike, including cached or late notifications.
fn stable_defaults() -> Option<Retained<AnyObject>> {
    if crate::startup::is_developer_preview() {
        return None;
    }
    crate::macos_preferences::app_defaults()
}

pub(crate) fn enabled() -> bool {
    stable_defaults().is_some_and(|defaults| is_enabled(&defaults))
}

pub(crate) fn set_enabled(enabled: bool) {
    if let Some(defaults) = stable_defaults() {
        set_checking(&defaults, enabled);
    }
}

fn set_checking(defaults: &AnyObject, enabled: bool) {
    unsafe {
        let _: () = msg_send![defaults, setBool: !enabled
            forKey: &*NSString::from_str(DISABLED)];
    }
}

pub(crate) fn skip(version: Version) {
    if let Some(defaults) = stable_defaults() {
        write(&defaults, SKIPPED, &version_text(version));
    }
}

fn offer(
    defaults: &AnyObject,
    installed: Version,
    latest: Version,
    fetched_at: Option<u64>,
) -> Option<Version> {
    if !is_enabled(defaults) {
        return None;
    }
    let number = version_text(latest);
    if let Some(timestamp) = fetched_at {
        write(defaults, CACHE, &format!("{timestamp}:{number}"));
    }
    (latest > installed && read(defaults, SKIPPED).as_deref() != Some(&number)).then_some(latest)
}

/// Recheck preferences on delivery: Settings may have changed during the request.
pub(crate) fn finish(latest: Version, fresh: bool) -> Option<Version> {
    let defaults = stable_defaults()?;
    let installed = parse_version(env!("CARGO_PKG_VERSION"))?;
    offer(
        &defaults,
        installed,
        latest,
        if fresh { now() } else { None },
    )
}

pub(crate) fn probe(sender: Sender<CompositorMessage>) {
    if crate::lifecycle_producers::GLOBAL.closing() {
        return;
    }
    let Some(defaults) = stable_defaults().filter(|d| is_enabled(d)) else {
        return;
    };
    if let Some(latest) = now().and_then(|n| cached(&defaults, n)) {
        let _ = sender.try_send(CompositorMessage::AppReleaseChecked {
            latest,
            fresh: false,
        });
        return;
    }
    if RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("cocoa-way-update".into())
        .spawn(move || {
            if let Some(latest) = fetch()
                && !crate::lifecycle_producers::GLOBAL.closing()
            {
                let _ = sender.try_send(CompositorMessage::AppReleaseChecked {
                    latest,
                    fresh: true,
                });
            }
            RUNNING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos_preferences::tests::OwnedSuite;

    #[test]
    fn accepts_only_stable_official_tag_format_and_builds_its_own_link() {
        let payload = |tag: &str, draft: bool, prerelease: bool| {
            serde_json::to_vec(&serde_json::json!({
                "tag_name": tag,
                "draft": draft,
                "prerelease": prerelease,
                "html_url": "https://example.invalid/other"
            }))
            .unwrap()
        };
        let latest = stable_release(&payload("v2.10.1", false, false)).unwrap();
        assert_eq!(latest, (2, 10, 1));
        assert_eq!(
            release_page(latest),
            "https://github.com/J-x-Z/cocoa-way/releases/tag/v2.10.1"
        );
        for tag in [
            "2.2.0",
            "v2.2",
            "v2.2.0-rc1",
            "v2.2.0+local",
            "vv2.2.0",
            "v2.2.0/other",
            "v02.2.0",
        ] {
            assert_eq!(stable_release(&payload(tag, false, false)), None);
        }
        assert_eq!(stable_release(&payload("v2.2.0", true, false)), None);
        assert_eq!(stable_release(&payload("v2.2.0", false, true)), None);
        assert_eq!(stable_release(br#"{"tag_name":"v2.2.0"}"#), None);
        assert_eq!(stable_release(b"<html>offline</html>"), None);
        let mut large = payload("v2.2.0", false, false);
        large.resize(MAX_BYTES + 1, b' ');
        assert_eq!(stable_release(&large), None);
    }

    #[test]
    fn skipping_one_version_does_not_hide_future_releases() {
        let suite = OwnedSuite::new();
        let prefs = suite.defaults();
        let installed = (2, 9, 9);
        let next = (2, 10, 0);
        assert!(is_enabled(&prefs));
        assert_eq!(offer(&prefs, installed, (2, 9, 8), None), None);
        assert_eq!(offer(&prefs, installed, installed, None), None);
        assert_eq!(offer(&prefs, installed, next, None), Some(next));
        write(&prefs, SKIPPED, "2.10.0");
        assert_eq!(offer(&prefs, installed, next, Some(100)), None);
        assert_eq!(cached(&prefs, 101), Some(next));
        assert_eq!(offer(&prefs, installed, (2, 10, 1), None), Some((2, 10, 1)));
    }

    #[test]
    fn disabling_ignores_an_in_flight_check_and_can_be_reversed() {
        let suite = OwnedSuite::new();
        let prefs = suite.defaults();
        set_checking(&prefs, false);
        assert!(!is_enabled(&prefs));
        assert_eq!(offer(&prefs, (2, 1, 5), (2, 2, 0), Some(100)), None);
        assert_eq!(read(&prefs, CACHE), None);
        set_checking(&prefs, true);
        assert_eq!(
            offer(&prefs, (2, 1, 5), (2, 2, 0), Some(101)),
            Some((2, 2, 0))
        );
    }

    #[test]
    fn relaunch_uses_cache_without_extending_its_lifetime() {
        let suite = OwnedSuite::new();
        let prefs = suite.defaults();
        let v = (2, 2, 0);
        assert_eq!(offer(&prefs, v, v, Some(100)), None);
        assert_eq!(cached(&prefs, 99), None);
        assert_eq!(cached(&prefs, 100 + CACHE_SECONDS - 1), Some(v));
        assert_eq!(offer(&prefs, (2, 1, 5), v, None), Some(v));
        assert_eq!(cached(&prefs, 100 + CACHE_SECONDS), None);
        for broken in [
            "no-time",
            "100:v2.2.0",
            "100:2.2.0+extra",
            "100:not-a-release",
        ] {
            write(&prefs, CACHE, broken);
            assert_eq!(cached(&prefs, 101), None);
        }
    }

    #[test]
    #[ignore = "requires the live public GitHub releases API"]
    fn github_release_smoke() {
        let latest = fetch().expect("GitHub did not return a stable Cocoa-Way release");
        println!("latest: {}", release_page(latest));
    }
}
