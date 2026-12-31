//! Private V7 console, not an arbitrary Windows or process launcher.
//! The owner verifies guest evidence and clone reclamation. Expose only
//! bounded counts, not paths, guest IDs, the console journal or user input.
use super::{BAD, DisplayTiming};
use crate::game_preview::windows::{PYTHON, entry};
use serde_json::Value;
use std::io;
use std::process::Command;

#[path = "prewarm.rs"]
mod prewarm;
pub(crate) use prewarm::{ready_command, validate_ready};

const NOT_READY: &str =
    "Windows preview could not start. Verify the local kit, exclusive access and external storage.";
const NOT_STARTED: &str = "Windows preview ended before the game finished. Check that D:\\QA.CMD ran from the Windows desktop. The temporary copy was retained.";
const NOT_CLEAN: &str =
    "Game finished, but Windows shutdown or verification failed. The temporary copy was retained.";
const INCOMPLETE: &str =
    "Windows preview incomplete. Check the local kit, game exit and guest shutdown.";

pub(crate) fn failure(bytes: &[u8]) -> io::Error {
    let mut started = false;
    let mut drained = false;
    for line in bytes
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .take(7)
    {
        let Ok(event) = serde_json::from_slice::<Value>(line) else {
            return io::Error::other(INCOMPLETE);
        };
        match event["event"].as_str() {
            Some("run") => started = true,
            Some("gpu-drained") if started => drained = true,
            Some("receipt")
                if started
                    && event["passed"] == false
                    && event["reclaimed"] == false
                    && event["retained"].is_string() =>
            {
                return io::Error::other(if drained { NOT_CLEAN } else { NOT_STARTED });
            }
            _ => {}
        }
    }
    io::Error::other(if bytes.is_empty() {
        NOT_READY
    } else {
        INCOMPLETE
    })
}

pub(crate) fn command(qa: bool) -> io::Result<Command> {
    let (path, pin) =
        entry().ok_or_else(|| io::Error::other("Windows preview kit unavailable."))?;
    let mut cmd = Command::new(PYTHON);
    cmd.current_dir(path.parent().unwrap())
        .arg("-IBS")
        .arg(path)
        .args([
            "--allow-boot",
            "--mode",
            if qa { "script" } else { "interactive" },
            "--base-sha256",
            &pin,
        ]);
    Ok(cmd)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct WindowsStats {
    #[serde(flatten)]
    pub display: DisplayTiming,
    pub input_edges: u64,
    pub transfer_bytes: u64,
}

#[derive(serde::Serialize)]
pub(crate) struct WindowsReceipt {
    pub summary: WindowsStats,
    backend: &'static str,
    input_origin: &'static str,
    clone_reclaimed: bool,
    human_verified: bool,
}

fn digest(value: &Value) -> bool {
    value.as_str().is_some_and(hex_digest)
}

fn hex_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn validate(qa: bool, bytes: &[u8]) -> io::Result<WindowsReceipt> {
    let bad = || io::Error::other(BAD);
    let rows = bytes
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .take(7)
        .map(serde_json::from_slice::<Value>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| bad())?;
    let [begin, console, drained, other @ .., close, end] = rows.as_slice() else {
        return Err(bad());
    };
    let mode = if qa { "script" } else { "interactive" };
    let origin = if qa { "scripted" } else { "focused-window" };
    if begin["event"] != "run"
        || begin["mode"] != mode
        || begin["timeout_seconds"] != 800
        || !begin["path"].is_string()
        || begin["path"] != close["path"]
        || begin["path"] != end["run"]
        || console["event"] != "console-started"
        || console["inputs"] != "window-only"
        || drained["event"] != "gpu-drained"
        || drained["guest_off"] != false
        || !(other.is_empty() || (other.len() == 1 && other[0]["event"] == "console-closed"))
        || close["event"] != "receipt"
        || close["passed"] != true
        || close["reclaimed"] != true
        || close["retained"] != Value::Null
        || !digest(&close["sha256"])
        || close["sha256"] != end["receipt_sha256"]
        || end["passed"] != true
        || end["mode"] != mode
        || end["stop"] != "guest-off"
        || end["input_origin"] != origin
        || end["window_key_press"] != !qa
        || end["human_verified"] != false
        || !digest(&end["untimed_sha256"])
    {
        return Err(bad());
    }
    let host = &end["host"];
    let gpu_frames = end["gpu_completed"].as_u64().ok_or_else(bad)?;
    let summary = WindowsStats {
        display: DisplayTiming::checked(
            gpu_frames,
            end["presented"].as_u64().ok_or_else(bad)?,
            end["unreported"].as_u64().ok_or_else(bad)?,
        )?,
        input_edges: host["inputs"].as_u64().ok_or_else(bad)?,
        transfer_bytes: host["submit_bytes"].as_u64().ok_or_else(bad)?,
    };
    if host["schema"] != "cw.win.q2.v7"
        || host["closed"] != true
        || host["pending"] != 0
        || host["mode"] != 2
        || host["script"] != u64::from(qa)
        || !(1..=1800).contains(&gpu_frames)
        || host["frames"] != gpu_frames
        || summary.input_edges == 0
        || summary.transfer_bytes == 0
        || (qa
            && (gpu_frames != 300
                || summary.input_edges != 138
                || host["stop"] != 4
                || end["untimed_sha256"]
                    != "f6abfd22cef0d82ba326ed1b4f8592051e04899d8d5c4822d8dac7a8f7f98f3d"))
        || (!qa && !matches!(host["stop"].as_u64(), Some(2..=4)))
    {
        return Err(bad());
    }
    Ok(WindowsReceipt {
        summary,
        backend: "windows-arm64-q2",
        input_origin: origin,
        clone_reclaimed: true,
        human_verified: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lines(rows: &[Value]) -> Vec<u8> {
        rows.iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n")
            .into_bytes()
    }

    fn events() -> Vec<Value> {
        let hash = "a".repeat(64);
        vec![
            json!({"event":"run","mode":"script","path":"/private/run","timeout_seconds":800}),
            json!({"event":"console-started","inputs":"window-only"}),
            json!({"event":"gpu-drained","guest_off":false}),
            json!({"event":"receipt","path":"/private/run","passed":true,"sha256":hash,"reclaimed":true,"retained":null}),
            json!({"stop":"guest-off","run":"/private/run","passed":true,"mode":"script","receipt_sha256":hash,
             "gpu_completed":300, "presented":299, "unreported":1, "human_verified":false, "input_origin":"scripted",
             "window_key_press":false,"untimed_sha256":"f6abfd22cef0d82ba326ed1b4f8592051e04899d8d5c4822d8dac7a8f7f98f3d",
             "host":{"schema":"cw.win.q2.v7","mode":2,"script":1,"pending":0,"closed":true,
                      "inputs":138,"stop":4,"frames":300,"submit_bytes":460143}}),
        ]
    }

    #[test]
    fn failure_distinguishes_preflight_and_reclamation_without_private_paths() {
        let mut r = events();
        r[3]["passed"] = json!(false);
        r[3]["reclaimed"] = json!(false);
        r[3]["retained"] = json!("/private/clone");
        assert_eq!(failure(&[]).to_string(), NOT_READY);
        assert_eq!(failure(&lines(&r[..4])).to_string(), NOT_CLEAN);
        r.remove(2);
        assert_eq!(failure(&lines(&r[..3])).to_string(), NOT_STARTED);
        r[2]["retained"] = Value::Null;
        assert_eq!(failure(&lines(&r[..3])).to_string(), INCOMPLETE);
    }

    #[test]
    fn includes_only_closed_and_reclaimed_sessions_without_paths() {
        let mut r = events();
        let v = validate(true, &lines(&r)).unwrap();
        assert_eq!(v.summary.display.unreported, 1);
        assert!(!serde_json::to_string(&v).unwrap().contains("/private/"));
        assert!(validate(false, &lines(&r)).is_err());
        for (index, field, value) in [
            (0, "mode", json!("interactive")),
            (1, "inputs", json!("tty")),
            (2, "guest_off", json!(true)),
            (3, "reclaimed", json!(false)),
            (3, "retained", json!("hold")),
            (4, "run", json!("other")),
            (4, "receipt_sha256", json!("b".repeat(64))),
            (4, "presented", json!(u64::MAX)),
            (4, "unreported", json!(0)),
            (4, "stop", json!("killed")),
        ] {
            let mut bad = r.clone();
            bad[index][field] = value;
            assert!(validate(true, &lines(&bad)).is_err(), "{field}");
        }
        r.insert(3, json!({"event":"console-closed"}));
        assert!(validate(true, &lines(&r)).is_ok());
        r.insert(3, json!({"event":"console-closed"}));
        assert!(validate(true, &lines(&r)).is_err());
    }

    #[test]
    fn interactive_requires_window_input_and_a_matching_mode() {
        let mut r = events();
        r[0]["mode"] = json!("interactive");
        r[4]["mode"] = json!("interactive");
        r[4]["host"]["script"] = json!(0);
        r[4]["input_origin"] = json!("focused-window");
        assert!(validate(false, &lines(&r)).is_err());
        r[4]["window_key_press"] = json!(true);
        assert!(validate(false, &lines(&r)).is_ok());
    }
}
