//! Explicit local launches only. Not compiled into the MCP binary.
use std::fs::{File, TryLockError};
use std::io::{self, Read};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

use serde_json::Value;

use crate::game_preview::Kit;

#[path = "game_session/cadence.rs"]
pub(crate) mod cadence;

#[path = "game_session/libre.rs"]
pub(crate) mod libre;

#[path = "game_session/fte.rs"]
pub(crate) mod fte;

#[path = "game_session/scene12.rs"]
pub(crate) mod scene12;

#[path = "game_session/library.rs"]
pub(crate) mod library;

#[path = "game_session/local_app.rs"]
pub(crate) mod local_app;

#[path = "game_session/windows_payload.rs"]
pub(crate) mod windows_payload;

#[path = "game_session/windows.rs"]
pub(crate) mod windows;

#[path = "game_session/scanout.rs"]
pub(crate) mod scanout;

#[path = "game_session/proton.rs"]
pub(crate) mod proton;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Game {
    Sopwith(Kit),
    ProtonQa(crate::game_preview::ProtonKit),
    WindowsSopwith,
    WindowsReady,
    WindowsScanout,
    LibreQuake,
    LibreAudioQa,
    Fte(crate::game_preview::FteKit),
    Scene12,
    LocalApp(bool),
}

#[derive(serde::Serialize)]
#[serde(untagged)]
pub(crate) enum Played {
    Sopwith(GameReceipt),
    ProtonQa(proton::Receipt),
    WindowsSopwith(windows::WindowsReceipt),
    WindowsReady(windows::WindowsReceipt),
    WindowsScanout(scanout::Receipt),
    LibreQuake(libre::LibreReceipt),
    Fte(fte::Receipt),
    Scene12(scene12::Receipt),
    LocalApp(local_app::Stats),
}

const BAD: &str = "The game preview receipt did not match the launch.";
pub(crate) const LIMIT: u64 = 64 * 1024;

pub(crate) const NO_DISPLAY_TIMES: &str =
    "No display timestamps were reported. Keep the game window visible on one display and retry.";

// Timestamps describe observations, not whether GPU work completed or a person saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Coverage {
    None,
    Partial,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct DisplayTiming {
    pub gpu_frames: u64,
    pub presented_timestamps: u64,
    pub unreported: u64,
    timing_coverage: Coverage,
}

impl DisplayTiming {
    pub(crate) fn checked(
        gpu_frames: u64,
        presented_timestamps: u64,
        unreported: u64,
    ) -> io::Result<Self> {
        if gpu_frames == 0 || presented_timestamps.checked_add(unreported) != Some(gpu_frames) {
            return Err(io::Error::other(BAD));
        }
        let timing_coverage = match (presented_timestamps, unreported) {
            (0, _) => Coverage::None,
            (_, 0) => Coverage::Complete,
            _ => Coverage::Partial,
        };
        Ok(Self {
            gpu_frames,
            presented_timestamps,
            unreported,
            timing_coverage,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct GameStats {
    pub input_pairs: u64,
    #[serde(flatten)]
    pub display: DisplayTiming,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_bytes: Option<u64>,
}

#[derive(serde::Serialize)]
pub(crate) struct GameReceipt {
    pub summary: GameStats,
    #[serde(flatten)]
    details: Value,
}

pub(crate) struct GameSession {
    child: Child,
    qa: bool,
    game: Game,
    payload: Option<windows_payload::Package>,
    local: Option<(crate::game_preview::AppRoute, library::Lease)>,
    _lease: PreviewLease,
}

// One preview per installation, even when the GUI and CLI choose different
// kits. The directory is never modified; the child has its own kit lease.
#[derive(Debug)]
struct PreviewLease(File);

impl PreviewLease {
    fn acquire(bin: &Path) -> io::Result<Self> {
        let dir = File::open(bin)?;
        dir.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::WouldBlock,
                "The game preview is already running.",
            ),
            TryLockError::Error(e) => e,
        })?;
        Ok(Self(dir))
    }
}

impl Drop for PreviewLease {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl GameSession {
    pub fn start(game: Game, qa: bool) -> io::Result<(Self, ChildStdout)> {
        let command = match game {
            Game::WindowsSopwith => windows::command(qa)?,
            Game::WindowsReady => windows::ready_command(qa)?,
            Game::WindowsScanout => scanout::command(qa)?,
            _ => Self::linux_command(game, qa)?,
        };
        Self::spawn(game, qa, command, Stdio::null())
    }

    pub(crate) fn spawn(
        game: Game,
        qa: bool,
        command: Command,
        input: Stdio,
    ) -> io::Result<(Self, ChildStdout)> {
        let exe = std::env::current_exe()?;
        let lease = PreviewLease::acquire(exe.parent().ok_or_else(|| io::Error::other(BAD))?)?;
        Self::spawn_leased(lease, game, qa, command, input, None, false)
    }

    fn spawn_leased(
        lease: PreviewLease,
        game: Game,
        qa: bool,
        mut command: Command,
        input: Stdio,
        payload: Option<windows_payload::Package>,
        panel_stages: bool,
    ) -> io::Result<(Self, ChildStdout)> {
        command.env_clear().env("PATH", "/usr/bin:/bin");
        if panel_stages {
            command.env("CW_PANEL_STAGES", "1");
        }
        let mut child = command
            .stdin(input)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stream = child.stdout.take().expect("piped stdout");
        Ok((
            Self {
                child,
                qa,
                game,
                payload,
                local: None,
                _lease: lease,
            },
            stream,
        ))
    }

    fn linux_command(game: Game, qa: bool) -> io::Result<Command> {
        let path = match game {
            Game::WindowsSopwith | Game::WindowsReady | Game::WindowsScanout => {
                return Err(io::Error::other(BAD));
            }
            Game::Sopwith(kit) => kit
                .runner()
                .ok_or_else(|| io::Error::other("Sopwith preview kit unavailable."))?,
            Game::ProtonQa(kit) if qa => crate::game_preview::ProtonKit::discover()
                .filter(|(current, _)| *current == kit)
                .map(|(_, runner)| runner)
                .ok_or_else(|| {
                    io::Error::other("The local Proton test kit changed or is unavailable.")
                })?,
            Game::ProtonQa(_) => {
                return Err(io::Error::other("Proton testing requires scripted mode."));
            }
            Game::LibreQuake => crate::game_preview::libre_runner(qa)
                .ok_or_else(|| io::Error::other("LibreQuake preview kit unavailable."))?,
            Game::Fte(kit) => kit
                .runner(qa)
                .ok_or_else(|| io::Error::other("LibreQuake x64 preview kit unavailable."))?,
            Game::Scene12 if !qa => crate::game_preview::scene12_runner().ok_or_else(|| {
                io::Error::other("The local Scene12 Linux x64 kit is missing or invalid.")
            })?,
            Game::Scene12 => return Err(io::Error::other("Scene12 is interactive only.")),
            Game::LocalApp(_) => return Err(io::Error::other("Select an application locally.")),
            Game::LibreAudioQa if qa => crate::game_preview::libre_audio_runner()?,
            Game::LibreAudioQa => return Err(io::Error::other("Audio QA requires scripted mode.")),
        };
        let mut command = Command::new(&path);
        command.args(["run", if qa { "--qa" } else { "--interactive" }]);
        if matches!(game, Game::Sopwith(_)) {
            command.arg("--allow-unreported");
        }
        command.current_dir(path.parent().unwrap());
        Ok(command)
    }

    pub fn collect(stream: ChildStdout) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        stream.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(io::Error::other(BAD));
        }
        Ok(bytes)
    }

    pub fn finish(mut self, bytes: io::Result<Vec<u8>>) -> io::Result<Played> {
        let bytes = bytes?;
        let exit = self.child.wait()?.code();
        if let Game::LocalApp(dx12) = self.game {
            let package = self.payload.as_ref().ok_or_else(|| io::Error::other(BAD))?;
            let (route, runtime) = self.local.as_ref().ok_or_else(|| io::Error::other(BAD))?;
            return local_app::finish(dx12, *route, &runtime.root, &package.sha256, exit, &bytes)
                .map(Played::LocalApp);
        }
        match (exit, self.game) {
            (Some(5 | 6), Game::ProtonQa(kit)) => return Err(proton::failure(kit, &bytes)),
            (Some(code @ (5 | 6)), Game::Scene12) => return Err(scene12::failure(&bytes, code)),
            (Some(code @ (5 | 6)), Game::Fte(kit)) => {
                return Err(fte::failure(kit, self.qa, &bytes, code));
            }
            _ => {}
        }
        match exit {
            Some(0) => match self.game {
                Game::Sopwith(kit) => validate(kit, self.qa, &bytes).map(Played::Sopwith),
                Game::ProtonQa(kit) => proton::validate(kit, &bytes).map(Played::ProtonQa),
                Game::WindowsSopwith => {
                    windows::validate(self.qa, &bytes).map(Played::WindowsSopwith)
                }
                Game::WindowsReady => windows::validate_ready(&bytes).map(Played::WindowsReady),
                Game::WindowsScanout => {
                    scanout::validate(self.qa, &bytes).map(Played::WindowsScanout)
                }
                Game::LibreQuake => libre::validate(self.qa, &bytes).map(Played::LibreQuake),
                Game::Fte(kit) => fte::validate(kit, self.qa, &bytes).map(Played::Fte),
                Game::Scene12 => scene12::validate(&bytes).map(Played::Scene12),
                Game::LocalApp(_) => Err(io::Error::other(BAD)),
                Game::LibreAudioQa => libre::validate_audio(&bytes).map(Played::LibreQuake),
            },
            _ if matches!(self.game, Game::WindowsSopwith | Game::WindowsReady) => {
                Err(windows::failure(&bytes))
            }
            _ if self.game == Game::WindowsScanout => Err(scanout::failure(&bytes)),
            Some(3) => Err(io::Error::other(
                "The game preview kit or its state folder failed validation.",
            )),
            Some(4) => Err(io::Error::other("The game preview is already running.")),
            Some(code @ (5 | 6)) if self.game == Game::LibreQuake => {
                Err(libre::failure(self.qa, &bytes, code))
            }
            Some(5 | 6) if self.game == Game::LibreAudioQa => Err(io::Error::other(
                "LibreQuake audio QA failed. Check the local session and audio continuity report.",
            )),
            Some(6) => Err(io::Error::other(BAD)),
            _ => Err(io::Error::other(
                "The game preview stopped without a valid result.",
            )),
        }
    }
}

impl Drop for GameSession {
    fn drop(&mut self) {
        // Only this owner reaps this child. Its supervisor handles SIGTERM,
        // releases its window and stops the temporary guest as one group.
        if matches!(self.game, Game::LocalApp(_)) {
            let _ = self.cancel_local();
            let _ = self.child.wait();
        } else if let Ok(None) = self.child.try_wait() {
            unsafe {
                libc::kill(self.child.id() as libc::pid_t, libc::SIGTERM);
            }
            let _ = self.child.wait();
        }
    }
}

fn receipt_pair(manifest: &str, qa: bool, bytes: &[u8]) -> io::Result<(Value, Value)> {
    let bad = || io::Error::other(BAD);
    let parse = |line: &[u8]| serde_json::from_slice::<Value>(line).map_err(|_| bad());
    let mut lines = bytes.split(|&b| b == b'\n').filter(|v| !v.is_empty());
    let begin = parse(lines.next().ok_or_else(bad)?)?;
    let end = parse(lines.next().ok_or_else(bad)?)?;
    let id = begin["run"].as_str().ok_or_else(bad)?;
    let profile = if qa { "qa" } else { "interactive" };
    if lines.next().is_some()
        || id.len() != 32
        || !id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || [&begin, &end].iter().any(|v| {
            v["schema"] != 1
                || v["profile"] != profile
                || v["kit_sha256"] != manifest
                || v["diagnostic"] != true
                || v["run"] != id
        })
        || end["strict_accepted"] != false
    {
        return Err(bad());
    }
    Ok((begin, end))
}

fn validate(kit: Kit, qa: bool, bytes: &[u8]) -> io::Result<GameReceipt> {
    let bad = || io::Error::other(BAD);
    let (begin, end) = receipt_pair(kit.manifest(), qa, bytes)?;
    let id = &begin["run"];
    let profile = &begin["profile"];
    let live = &end["live"];
    let counters = &end["counters"];
    let frames = live["frames"].as_u64().filter(|&v| v > 0).ok_or_else(bad)?;
    let matched = counters["matched"].as_u64().ok_or_else(bad)?;
    let zero = counters["zero"].as_u64().ok_or_else(bad)?;
    let display = DisplayTiming::checked(frames, matched, zero)?;
    if live["held_at_exit"] != 0
        || live["guest_replay_matches"] != frames
        || counters["failed"] != 0
        || ["cpu", "dxmt", "gpu"]
            .iter()
            .any(|&k| counters[k] != frames)
    {
        return Err(bad());
    }
    let keys = live["window_key_downs"].as_u64().ok_or_else(bad)?;
    let valid = if qa {
        live["source"] == "qa"
            && live["status"] == "qa-pass"
            && frames == 55
            && keys == 0
            && live["input_acks"] == 26
            && live["completed_pairs"] == 13
    } else {
        live["source"] == "window"
            && live["status"] == if keys == 0 { "no-input" } else { "played" }
            && live["completed_pairs"] == keys
            && keys
                .checked_mul(2)
                .is_some_and(|count| live["input_acks"] == count)
    };
    if !valid {
        return Err(bad());
    }
    let transfer_bytes = match kit {
        Kit::Portable | Kit::Gamepad if end.get("queue_v2").is_none() => None,
        Kit::Portable | Kit::Gamepad => return Err(bad()),
        Kit::Delta => Some(delta_bytes(&end, frames, matched, qa).ok_or_else(bad)?),
    };
    Ok(GameReceipt {
        summary: GameStats {
            input_pairs: live["completed_pairs"].as_u64().ok_or_else(bad)?,
            display,
            transfer_bytes,
        },
        details: serde_json::json!({
            "id":"sopwith", "profile":profile, "run":id, "diagnostic":true, "strict_accepted":false,
            "live":live, "counters":counters, "kit":kit.id(), "transport":kit.transport()
        }),
    })
}

// Cross-check the two alternating Q2 leases independently of presentation.
// Each GPU completion returns a lease, even if CA reported no display time.
fn delta_bytes(end: &Value, frames: u64, matched: u64, qa: bool) -> Option<u64> {
    let q = &end["queue_v2"];
    let edges = end["live"]["input_acks"].as_u64()?;
    if !(1..=320).contains(&frames)
        || edges > 1920
        || end["variant"] != "q2-dual-r8uint-v1"
        || q["admitted"] != frames
        || q["done_writes"] != frames
        || q["pending"] != 0
        || q["cpu_readback_bytes"] != 0
        || end["positive_presented_times"] != matched
    {
        return None;
    }
    let [first, second] = q["targets"].as_array()?.as_slice() else {
        return None;
    };
    let mut positives = 0;
    for (target, id, done) in [(first, 1, frames.div_ceil(2)), (second, 2, frames / 2)] {
        let count = target["positive"].as_u64()?;
        if target["id"] != id
            || target["completed"] != done
            || target["zero"] != done.checked_sub(count)?
        {
            return None;
        }
        positives += count;
    }
    let full = q["full"].as_u64()?;
    let patch = frames.checked_sub(full)?;
    let payload = q["packed_payload_bytes"].as_u64()?;
    let headers = q["span_header_bytes"].as_u64()?;
    let uploaded = q["requested_box_bytes"].as_u64()?;
    if positives != matched
        || full < frames.min(2)
        || q["patch"] != patch
        || headers % 4 != 0
        || headers > 256 * 4 * patch
        || payload < 16000 * full + headers / 4
        || payload > uploaded
        || uploaded > 16000 * frames
        || uploaded % 80 != 0
        || end["dxmt_upload_bytes"] != uploaded
    {
        return None;
    }
    // Q2 has a fixed greeting, input records, per-frame control and one submit.
    let submits = frames * 400 + headers + payload;
    let bytes = 40 + edges * 120 + frames * 192 + submits;
    if submits > frames * 16400 - patch
        || q["submit_bytes"] != submits
        || q["application_bytes"] != bytes
        || (qa
            && (full != 2
                || bytes != 120488
                || uploaded != 768720
                || q["lease_sha256"]
                    != "3ff62caf5285854cbe35a0bd4f7795a0e27c4e572d89db103c031b95fbe70ecc"))
    {
        return None;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn validate(qa: bool, bytes: &[u8]) -> io::Result<GameReceipt> {
        super::validate(Kit::Portable, qa, bytes)
    }
    use serde_json::json;
    #[test]
    fn completion_is_not_presentation() {
        for (shown, coverage) in [(0, "none"), (1, "partial"), (2, "complete")] {
            let record = DisplayTiming::checked(2, shown, 2 - shown).unwrap();
            assert_eq!(json!(record)["timing_coverage"], coverage);
        }
        for (frames, shown, missing) in [(0, 0, 0), (5, 2, 1), (1, u64::MAX, 2)] {
            assert!(DisplayTiming::checked(frames, shown, missing).is_err());
        }
    }

    #[test]
    fn different_kits_share_one_nonblocking_lease_without_state_files() {
        let bin = tempfile::tempdir().unwrap();
        let first = PreviewLease::acquire(bin.path()).unwrap();
        assert_eq!(
            PreviewLease::acquire(bin.path()).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(first);
        let _next = PreviewLease::acquire(bin.path()).unwrap();
        assert!(bin.path().read_dir().unwrap().next().is_none());
    }

    #[test]
    fn delta_requires_matching_kit_balanced_leases_and_exact_bytes() {
        let start = json!({"run":"a".repeat(32),"schema":1,"profile":"interactive",
            "diagnostic":true,"kit_sha256":Kit::Delta.manifest()});
        let mut end = start.clone();
        end["strict_accepted"] = json!(false);
        end["variant"] = json!("q2-dual-r8uint-v1");
        end["live"] = json!({"source":"window","status":"no-input","frames":2,"window_key_downs":0,
            "held_at_exit":0,"guest_replay_matches":2,"completed_pairs":0,"input_acks":0});
        end["counters"] = json!({"failed":0,"cpu":2,"dxmt":2,"gpu":2,"matched":1,"zero":1});
        end["positive_presented_times"] = json!(1);
        end["dxmt_upload_bytes"] = json!(32000);
        end["queue_v2"] = json!({"admitted":2,"done_writes":2,"pending":0,"full":2,"patch":0,
            "cpu_readback_bytes":0,"requested_box_bytes":32000,"packed_payload_bytes":32000,
            "span_header_bytes":0,"submit_bytes":32800,"application_bytes":33224,
            "targets":[{"id":1,"completed":1,"positive":0,"zero":1},
                       {"id":2,"completed":1,"positive":1,"zero":0}]});
        let check = |kit, value: &Value| {
            super::validate(kit, false, format!("{start}\n{value}\n").as_bytes())
        };
        assert_eq!(
            check(Kit::Delta, &end).unwrap().summary.transfer_bytes,
            Some(33224)
        );
        assert!(check(Kit::Portable, &end).is_err());
        for (path, value) in [
            ("/variant", json!("portable")),
            ("/queue_v2/pending", json!(1)),
            ("/queue_v2/targets/1/id", json!(1)),
            ("/queue_v2/targets/1/positive", json!(u64::MAX)),
            ("/queue_v2/targets/0/zero", json!(0)),
            ("/queue_v2/full", json!(u64::MAX)),
            ("/queue_v2/span_header_bytes", json!(u64::MAX)),
            ("/queue_v2/submit_bytes", json!(1)),
            ("/queue_v2/application_bytes", json!(33225)),
            ("/dxmt_upload_bytes", json!(0)),
        ] {
            let mut changed = end.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert!(check(Kit::Delta, &changed).is_err(), "{path}");
        }
    }
    #[test]
    fn require_matching_complete_receipts() {
        let mut start = json!({"run":"a".repeat(32),"schema":1,"profile":"interactive",
            "diagnostic":true, "kit_sha256":Kit::Portable.manifest()});
        let mut end = start.clone();
        end["strict_accepted"] = json!(false);
        end["live"] = json!({"source":"window","status":"no-input","frames":2,"window_key_downs":0,
            "held_at_exit":0,"guest_replay_matches":2,"completed_pairs":0,"input_acks":0});
        end["counters"] = json!({"failed":0,"cpu":2,"dxmt":2,"gpu":2,"matched":1,"zero":1});
        let pair = |a: &Value, b: &Value| format!("{a}\n{b}\n");
        let raw = pair(&start, &end);
        let checked = serde_json::to_value(validate(false, raw.as_bytes()).unwrap()).unwrap();
        assert_eq!(checked["summary"]["unreported"], 1);
        assert_eq!(checked["summary"]["timing_coverage"], "partial");
        assert_eq!(checked["live"]["status"], "no-input");
        assert!(super::validate(Kit::Gamepad, false, raw.as_bytes()).is_err());
        let pad = raw.replace(Kit::Portable.manifest(), Kit::Gamepad.manifest());
        let pad = super::validate(Kit::Gamepad, false, pad.as_bytes()).unwrap();
        assert_eq!(pad.details["transport"], "portable");
        assert_eq!(pad.details["kit"], "gamepad");
        assert_eq!(pad.summary.input_pairs, 0);
        let mut played = end.clone();
        played["live"]["status"] = json!("played");
        played["live"]["window_key_downs"] = json!(2);
        played["live"]["completed_pairs"] = json!(2);
        played["live"]["input_acks"] = json!(4);
        assert_eq!(
            validate(false, pair(&start, &played).as_bytes())
                .unwrap()
                .summary
                .input_pairs,
            2
        );
        played["live"]["input_acks"] = json!(3);
        assert!(validate(false, pair(&start, &played).as_bytes()).is_err());
        assert!(validate(true, raw.as_bytes()).is_err());
        assert!(validate(false, start.to_string().as_bytes()).is_err());
        assert!(validate(false, raw.repeat(2).as_bytes()).is_err());
        for (path, value) in [
            ("/live/status", json!("played")),
            ("/live/held_at_exit", json!(1)),
            ("/live/input_acks", json!(1)),
            ("/live/completed_pairs", json!(1)),
            ("/counters/zero", json!(0)),
            ("/counters/zero", json!(u64::MAX)),
            ("/counters/gpu", json!(1)),
            ("/live/guest_replay_matches", json!(1)),
            ("/strict_accepted", json!(true)),
        ] {
            let mut changed = end.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert!(validate(false, pair(&start, &changed).as_bytes()).is_err());
        }
        start["run"] = json!("b".repeat(32));
        assert!(validate(false, pair(&start, &end).as_bytes()).is_err());
    }
}
