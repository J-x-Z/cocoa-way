//! PW11 sends only a launch binding and one post-shutdown result. It is
//! interactive only, unlike the older V7 scripted receipt or R9 scanout.
use super::{BAD, DisplayTiming, WindowsReceipt, WindowsStats};
use crate::game_preview::windows::{PYTHON, READY_BINDING, ready};
use serde::Deserialize;
use std::io;
use std::process::Command;

pub(crate) fn ready_command(qa: bool) -> io::Result<Command> {
    if qa {
        return Err(io::Error::other(
            "The prewarmed window requires interactive play.",
        ));
    }
    let path = ready().ok_or_else(|| io::Error::other("Windows preview kit unavailable."))?;
    let mut cmd = Command::new(PYTHON);
    cmd.current_dir(path.parent().unwrap())
        .arg("-IBS")
        .arg(path)
        .args(["--allow-boot", "--binding-sha256", READY_BINDING]);
    Ok(cmd)
}

const SCHEMA: &str = "cw.pw11.window.1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    event: String,
    schema: String,
    trial: String,
    mode: String,
    binding: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Clear {
    clear_count: u64,
    gpu_completed: u64,
    ca_callbacks: u64,
    game_tickets: u64,
    guest_ready_to_grid_ns: u64,
    clear_ready_to_grid_ns: u64,
    request1_to_positive1_ns: u64,
    first_positive_serial: u64,
}

impl Clear {
    fn valid(&self) -> bool {
        self.clear_count == 1
            && self.gpu_completed == 1
            && self.ca_callbacks == 1
            && self.game_tickets == 0
            && (1..64_000_000).contains(&self.clear_ready_to_grid_ns)
            && self.guest_ready_to_grid_ns > self.clear_ready_to_grid_ns
            && self.guest_ready_to_grid_ns < 4_000_000_000
            && (1..4_000_000_000).contains(&self.request1_to_positive1_ns)
            && self.first_positive_serial == 1
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct End {
    event: String,
    schema: String,
    trial: String,
    mode: String,
    binding: String,
    receipt_sha256: String,
    passed: bool,
    stop: String,
    reclaimed: bool,
    input_origin: String,
    window_key_press: bool,
    human_verified: bool,
    gpu_completed: u64,
    presented: u64,
    unreported: u64,
    input_edges: u64,
    transfer_bytes: u64,
    preflight: Clear,
}

pub(crate) fn validate_ready(bytes: &[u8]) -> io::Result<WindowsReceipt> {
    let bad = || io::Error::other(BAD);
    // Struct deserialization alone would also accept positional arrays.
    // No field in this wire format permits an array or a literal '['.
    let mut lines = bytes.split(|&b| b == b'\n');
    let (Some(first), Some(last), Some([]), None) =
        (lines.next(), lines.next(), lines.next(), lines.next())
    else {
        return Err(bad());
    };
    if bytes.contains(&b'[') {
        return Err(bad());
    }
    let start: Start = serde_json::from_slice(first).map_err(|_| bad())?;
    let end: End = serde_json::from_slice(last).map_err(|_| bad())?;
    if start.event != "start"
        || end.event != "end"
        || start.schema != SCHEMA
        || end.schema != SCHEMA
        || !super::hex_digest(READY_BINDING)
        || start.binding != READY_BINDING
        || end.binding != READY_BINDING
        || start.mode != "interactive"
        || end.mode != "interactive"
        || start.trial != end.trial
        || start.trial.len() != 6
        || start.trial == "000000"
        || !start.trial.bytes().all(|b| b.is_ascii_digit())
        || !super::hex_digest(&end.receipt_sha256)
        || !end.passed
        || end.stop != "guest-off"
        || !end.reclaimed
        || end.input_origin != "focused-window"
        || !end.window_key_press
        || end.human_verified
        || !(1..=1800).contains(&end.gpu_completed)
        || end.presented == 0
        || end.input_edges == 0
        || end.transfer_bytes == 0
        || !end.preflight.valid()
    {
        return Err(bad());
    }
    Ok(WindowsReceipt {
        summary: WindowsStats {
            display: DisplayTiming::checked(end.gpu_completed, end.presented, end.unreported)?,
            input_edges: end.input_edges,
            transfer_bytes: end.transfer_bytes,
        },
        backend: "windows-arm64-q2-prewarmed",
        input_origin: "focused-window",
        clone_reclaimed: true,
        human_verified: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn rows() -> [Value; 2] {
        [
            json!({"event":"start","schema":SCHEMA,"mode":"interactive",
                   "trial":"000029","binding":READY_BINDING}),
            json!({"event":"end","schema":SCHEMA,"mode":"interactive","trial":"000029",
                   "binding":READY_BINDING,"receipt_sha256":"f".repeat(64),
                   "passed":true,"stop":"guest-off","reclaimed":true,
                   "input_origin":"focused-window","window_key_press":true,"human_verified":false,
                   "gpu_completed":53,"presented":52,"unreported":1,"input_edges":5,"transfer_bytes":840000,
                   "preflight":{"clear_count":1,"gpu_completed":1,"ca_callbacks":1,"game_tickets":0,
                       "guest_ready_to_grid_ns":201000000,"clear_ready_to_grid_ns":2000000,
                       "first_positive_serial":1,"request1_to_positive1_ns":18000000}}),
        ]
    }

    fn encode(rows: &[Value; 2]) -> String {
        format!("{}\n{}\n", rows[0], rows[1])
    }

    #[test]
    fn interactive_totals_exclude_clear_and_omit_private_evidence() {
        let msg = encode(&rows());
        let result = validate_ready(msg.as_bytes()).unwrap();
        assert_eq!(
            result.summary.display,
            DisplayTiming::checked(53, 52, 1).unwrap()
        );
        let receipt = serde_json::to_string(&result).unwrap();
        for key in ["trial", "sha256", "binding", "grid_ns", "positive1_ns"] {
            assert!(!receipt.contains(key));
        }
        assert!(!result.human_verified);
        assert!(super::super::validate(false, msg.as_bytes()).is_err());
        assert!(ready_command(true).is_err());
    }

    #[test]
    fn rejects_mismatched_or_extra_records() {
        let msg = encode(&rows());
        let [start, end] = rows();
        for invalid in [
            msg.trim_end().to_owned(),
            format!("{start}\n"),
            format!("{end}\n{start}\n"),
            format!("{msg}\n"),
            msg.replacen("000029", "000030", 1),
            msg.replace("000029", "000000"),
            msg.replace(READY_BINDING, ""),
            msg.replace(READY_BINDING, &"f".repeat(64)),
            msg.replacen("interactive", "script", 1),
            msg.replacen("\"binding\":", "\"binding\":\"bad\",\"binding\":", 1),
            msg.replace("\"preflight\":{", "\"preflight\":{\"clear_count\":1,"),
        ] {
            assert!(validate_ready(invalid.as_bytes()).is_err());
        }
    }

    #[test]
    fn rejects_incomplete_or_ambiguous_window_results() {
        for (path, invalid) in [
            ("/binding", json!("other")),
            ("/stop", json!("closed")),
            ("/reclaimed", json!(false)),
            ("/input_origin", json!("scripted")),
            ("/window_key_press", json!(false)),
            ("/human_verified", json!(true)),
            ("/transfer_bytes", json!(0)),
            ("/presented", json!(0)),
            ("/unreported", json!(u64::MAX)),
            ("/preflight/clear_count", json!(2)),
            ("/preflight/game_tickets", json!(1)),
            ("/preflight/ca_callbacks", json!(0)),
            ("/preflight/gpu_completed", json!(false)),
            ("/preflight/first_positive_serial", json!(2)),
            ("/preflight/request1_to_positive1_ns", json!(0)),
            ("/preflight/clear_ready_to_grid_ns", json!(64000000)),
            ("/preflight/guest_ready_to_grid_ns", json!(4000000000_u64)),
            ("/preflight/guest_ready_to_grid_ns", json!(2000000)),
        ] {
            let mut events = rows();
            *events[1].pointer_mut(path).unwrap() = invalid;
            assert!(
                validate_ready(encode(&events).as_bytes()).is_err(),
                "{path}"
            );
        }
    }
}
