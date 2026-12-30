//! Only the local window may select the Windows game. This module is not part of MCP.
use super::{BAD, DisplayTiming};
use crate::game_preview::{self, windows::PYTHON};
use serde::{Deserialize, Serialize};
use std::{io, process::Command};

pub(super) fn command(qa: bool) -> io::Result<Command> {
    let tool = game_preview::windows::scanout()
        .ok_or_else(|| io::Error::other("The local Windows direct preview is unavailable."))?;
    let mut cmd = Command::new(PYTHON);
    cmd.current_dir(tool.parent().ok_or_else(invalid)?)
        .arg("-IBS")
        .arg(tool)
        .args(["run", if qa { "qa" } else { "live" }, "--one-shot"]);
    Ok(cmd)
}

pub(super) fn failure(bytes: &[u8]) -> io::Error {
    io::Error::other(if bytes.is_empty() {
        "Windows could not start. Check the direct preview kit, available external space and guest lock."
    } else {
        "The Windows preview did not finish. Check game approval and shut down the temporary guest normally."
    })
}

fn invalid() -> io::Error {
    io::Error::other(BAD)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    event: String,
    trial: String,
    mode: String,
    entry: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct End {
    event: String,
    trial: String,
    mode: String,
    approval: String,
    proof: String,
    clean: bool,
    reclaimed: bool,
    human_verified: bool,
    game: Facts,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct Times {
    samples: u64,
    p50_ns: Option<u64>,
    p95_ns: Option<u64>,
    p99_ns: Option<u64>,
}

impl Times {
    fn bounded(self, count: u64) -> bool {
        match (self.samples, self.p50_ns, self.p95_ns, self.p99_ns) {
            (0, None, None, None) => true,
            (n, Some(a), Some(b), Some(c)) => {
                (1..=count).contains(&n) && a > 0 && a <= b && b <= c && c <= 480_000_000_000
            }
            _ => false,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Facts {
    gpu: u64,
    positive: u64,
    missing: u64,
    sent: u64,
    taken: u64,
    retired: u64,
    discarded: u64,
    rendered_inputs: Times,
    offer_to_ca: Times,
    readback_bytes: u64,
    upload_bytes: u64,
    blits: u64,
    joint_accepted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Stats {
    #[serde(flatten)]
    pub display: DisplayTiming,
    pub consumed: u64,
    pub dropped: u64,
    pub consumed_on_timed_frames: u64,
    pub joint_accepted: bool,
    host_observed_to_presented: Times,
    host_offer_to_presented: Times,
}

#[derive(Serialize)]
pub(crate) struct Receipt {
    pub summary: Stats,
    backend: &'static str,
    input_origin: &'static str,
    guest_off: bool,
    clone_reclaimed: bool,
    human_verified: bool,
    system_ddi: bool,
}

pub(super) fn validate(qa: bool, bytes: &[u8]) -> io::Result<Receipt> {
    let [a, b] = super::fte::rows(bytes)?;
    let start: Start = serde_json::from_slice(a).map_err(|_| invalid())?;
    let end: End = serde_json::from_slice(b).map_err(|_| invalid())?;
    let f = &end.game;
    let display = DisplayTiming::checked(f.gpu, f.positive, f.missing)?;
    if start.event != "start"
        || start.entry != game_preview::windows::SCANOUT_SHA
        || start.mode != if qa { "qa" } else { "live" }
        || start.trial.len() != 6
        || !start.trial.bytes().all(|x| x.is_ascii_digit())
        || start.trial == "000000"
        || end.event != "end"
        || end.trial != start.trial
        || end.mode != start.mode
        || end.approval != "window"
        || !end.clean
        || !end.reclaimed
        || end.human_verified
        || end.proof.len() != 64
        || !end
            .proof
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || !matches!(f.gpu, 1..=384)
        || f.readback_bytes != 0
        || f.upload_bytes != 0
        || f.blits != 0
        || f.taken > f.sent
        || f.sent
            .checked_add(f.retired)
            .is_none_or(|n| n > 65536 || n - f.taken != f.discarded)
        || !f.rendered_inputs.bounded(f.taken)
        || !f.offer_to_ca.bounded(f.positive)
        || f.offer_to_ca.samples != f.positive
        || f.positive == 0 && f.rendered_inputs.samples != 0
        || f.missing == 0 && f.rendered_inputs.samples != f.taken
        || f.joint_accepted && (f.taken == 0 || f.missing != 0 || f.gpu < 2)
        || qa && (f.taken != 12 || f.discarded != 0)
    {
        return Err(invalid());
    }
    Ok(Receipt {
        summary: Stats {
            display,
            consumed: f.taken,
            dropped: f.discarded,
            consumed_on_timed_frames: f.rendered_inputs.samples,
            joint_accepted: f.joint_accepted,
            host_observed_to_presented: f.rendered_inputs,
            host_offer_to_presented: f.offer_to_ca,
        },
        backend: "windows-arm64-prism-sopwith-cwp1-r9",
        input_origin: if qa { "scripted_qa" } else { "local_window" },
        guest_off: true,
        clone_reclaimed: true,
        human_verified: false,
        system_ddi: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Reduced from the first real trial. Model a window response here; the
    // actual terminal run remains ineligible for the local window route.
    fn sample() -> (serde_json::Value, serde_json::Value) {
        let a = json!({"event":"start","trial":"000001","mode":"qa",
                       "entry":game_preview::windows::SCANOUT_SHA});
        let b = json!({"event":"end","trial":"000001","mode":"qa","approval":"window",
            "proof":"1".repeat(64),"clean":true,"reclaimed":true,"human_verified":false,
            "game":{"gpu":291,"positive":290,"missing":1,"sent":12,"taken":12,"retired":0,"discarded":0,
                "rendered_inputs":{"samples":12,"p50_ns":25358292,"p95_ns":43058584,"p99_ns":43058584},
                "offer_to_ca":{"samples":290,"p50_ns":19628417,"p95_ns":25635792,"p99_ns":26242001},
                "readback_bytes":0,"upload_bytes":0,"blits":0,"joint_accepted":false}});
        (a, b)
    }

    #[test]
    fn distinguishes_scripted_input_and_missing_timestamps() {
        let (a, b) = sample();
        let rows = format!("{a}\n{b}\n");
        let r = validate(true, rows.as_bytes()).unwrap();
        assert_eq!(r.summary.display.unreported, 1);
        assert!(!r.summary.joint_accepted);
        assert!(!r.human_verified);
        assert!(validate(false, rows.as_bytes()).is_err());
        let duplicate = rows.replace("\"gpu\":291", "\"gpu\":291,\"gpu\":291");
        assert!(validate(true, duplicate.as_bytes()).is_err());
        for (k, v) in [
            ("clean", json!(false)),
            ("approval", json!("terminal")),
            ("trial", json!("000002")),
            ("human_verified", json!(true)),
        ] {
            let mut bad = b.clone();
            bad[k] = v;
            assert!(validate(true, format!("{a}\n{bad}\n").as_bytes()).is_err());
        }
        for (k, v) in [
            ("gpu", json!(290)),
            ("taken", json!(13)),
            ("sent", json!(u64::MAX)),
            ("joint_accepted", json!(true)),
            ("blits", json!(1)),
        ] {
            let mut bad = b.clone();
            bad["game"][k] = v;
            assert!(validate(true, format!("{a}\n{bad}\n").as_bytes()).is_err());
        }
    }

    #[test]
    fn neutral_live_session_is_not_a_play_pass() {
        let (mut a, mut b) = sample();
        a["mode"] = json!("live");
        b["mode"] = json!("live");
        let zero = json!({"samples":0,"p50_ns":null,"p95_ns":null,"p99_ns":null});
        let g = &mut b["game"];
        for field in ["positive", "sent", "taken"] {
            g[field] = json!(0);
        }
        g["gpu"] = json!(1);
        g["rendered_inputs"] = zero.clone();
        g["offer_to_ca"] = zero;
        let r = validate(false, format!("{a}\n{b}\n").as_bytes()).unwrap();
        assert!(!r.summary.joint_accepted);
        b["game"]["joint_accepted"] = json!(true);
        assert!(validate(false, format!("{a}\n{b}\n").as_bytes()).is_err());
    }
}
