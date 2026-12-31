//! Optional foreground supervisor for the private Windows QA clone only.
//! The kit owns the foreground TTY and the guest input socket. Never accept
//! a command stream from a pipe or forward guest input through the host UI.
use crate::game_preview::windows::{PYTHON, entry};
use crate::game_session::{Game, GameSession};
use crate::runtime_guide::windows_qa::pilot_path;
use serde_json::Value;
use std::io::{self, BufRead, BufReader, IsTerminal, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

fn invalid() -> io::Error {
    io::Error::other("Unexpected Windows QA console event.")
}

pub fn run() -> io::Result<Value> {
    if !io::stdin().is_terminal()
        || !io::stderr().is_terminal()
        || unsafe { libc::tcgetpgrp(libc::STDIN_FILENO) != libc::getpgrp() }
    {
        return Err(io::Error::other(
            "Windows QA requires a foreground terminal.",
        ));
    }
    let path = entry()
        .and_then(|(launcher, _)| pilot_path(&launcher))
        .ok_or_else(|| io::Error::other("Local Windows QA console unavailable."))?;
    let pilot = path.parent().ok_or_else(invalid)?;
    let mut cmd = Command::new(PYTHON);
    cmd.current_dir(pilot).arg("-IBS").arg(&path).args([
        "--allow-boot",
        "--mode",
        "script",
        "--owner-console",
    ]);
    let (session, stream) = GameSession::spawn(Game::WindowsSopwith, true, cmd, Stdio::inherit())?;
    eprintln!(
        "Guest-only QA. Type frame to inspect the guest before each action. The console window cannot type."
    );
    eprintln!(
        "run opens Run; clear clears it; d types D:\\QA.CMD; off types shutdown. Check the full text before enter."
    );
    let receipt = collect(stream, pilot, &mut io::stderr());
    let mut data = serde_json::to_value(session.finish(receipt)?)?;
    data["console_route"] = "owner-tty-fixed-v1".into();
    Ok(data)
}

// The owner journal contains local paths. Only expose a relative, validated
// guest preview name on the foreground TTY. Feed the normal Windows validator
// just its original (unmodified) run, window, drain, receipt and result rows.
fn collect(stream: impl Read, pilot: &Path, log: &mut impl Write) -> io::Result<Vec<u8>> {
    let mut receipt = Vec::new();
    let mut ready = false;
    let mut closed = false;
    let mut run = None;
    let mut lines = BufReader::new(stream.take(128 * 1024 + 1));
    let mut row = Vec::new();
    loop {
        row.clear();
        if lines.read_until(b'\n', &mut row)? == 0 {
            break;
        }
        let value: Value = serde_json::from_slice(&row).map_err(|_| invalid())?;
        let event = value["event"].as_str().unwrap_or("");
        match event {
            "run" if run.is_none() => {
                let path = Path::new(value["path"].as_str().ok_or_else(invalid)?);
                let id = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(invalid)?;
                if id.len() != 6
                    || !id.bytes().all(|b| b.is_ascii_digit())
                    || path.parent() != Some(&pilot.with_file_name("kit").join("target/runs"))
                {
                    return Err(invalid());
                }
                run = Some(id.to_string());
                receipt.extend_from_slice(&row);
                continue;
            }
            "owner-ready" if run.is_some() && !ready => ready = true,
            "game-closed" if ready && !closed => closed = true,
            "owner-sent" | "denied" | "rejected-typeahead" | "gate-changed" | "frame-busy"
            | "vm-frame"
                if ready => {}
            "console-started" | "console-closed" | "gpu-drained" | "receipt" | "" => {
                receipt.extend_from_slice(&row);
                continue;
            }
            _ => return Err(invalid()),
        }
        let phase = value["phase"].as_str().ok_or_else(invalid)?;
        if phase.is_empty()
            || phase.len() > 24
            || !phase.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        {
            return Err(invalid());
        }
        if event == "vm-frame" {
            let path = Path::new(value["path"].as_str().ok_or_else(invalid)?);
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(invalid)?;
            let id = run.as_ref().ok_or_else(invalid)?;
            let seq = value["seq"].as_u64().ok_or_else(invalid)?;
            let index = name
                .strip_suffix(&format!("-{seq}.png"))
                .ok_or_else(invalid)?;
            if index.len() != 2
                || !index.bytes().all(|b| b.is_ascii_digit())
                || path != pilot.join("target").join(id).join(name)
            {
                return Err(invalid());
            }
            writeln!(log, "Guest frame: v7/pilot/target/{id}/{name}")?;
        }
        let allowed = value["allowed"].as_array().ok_or_else(invalid)?;
        write!(log, "{phase} [{event}]")?;
        for key in allowed {
            match key.as_str() {
                Some(key @ ("run" | "clear" | "d" | "off" | "frame" | "enter")) => {
                    write!(log, " {key}")?
                }
                _ => return Err(invalid()),
            }
        }
        writeln!(log)?;
    }
    if lines.get_ref().limit() == 0 || receipt.len() > 64 * 1024 || !ready || !closed {
        return Err(io::Error::other(
            "Windows QA did not complete the console sequence.",
        ));
    }
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    const PILOT: &str = "/private/v7/pilot";
    const RUN: &str = "{\"event\":\"run\",\"path\":\"/private/v7/kit/target/runs/000123\"}\n";
    const READY: &str =
        "{\"event\":\"owner-ready\",\"phase\":\"desktop\",\"allowed\":[\"frame\"]}\n";
    const FRAME: &str = "{\"event\":\"vm-frame\",\"phase\":\"launch\",\"seq\":88,\"path\":\"/private/v7/pilot/target/000123/01-88.png\",\"allowed\":[\"frame\",\"d\"]}\n";
    const STOP: &str = "{\"event\":\"game-closed\",\"phase\":\"pause\",\"allowed\":[\"frame\"]}\n";

    #[test]
    fn journal_is_not_a_receipt_or_a_path_disclosure() {
        let data = [RUN, READY, FRAME, STOP].concat();
        let mut log = Vec::new();
        let receipt = collect(data.as_bytes(), Path::new(PILOT), &mut log).unwrap();
        assert_eq!(receipt, RUN.as_bytes());
        let log = String::from_utf8(log).unwrap();
        assert!(log.contains("v7/pilot/target/000123/01-88.png"));
        assert!(!log.contains("/private/"));
        assert!(super::super::game_session::windows::validate(true, &receipt).is_err());
        for invalid in [
            data.replace("01-88.png", "../88.png"),
            data.replace("01-88.png", "01-90.png"),
            data.replace("target/000123", "target/000222"),
            data.replace("\"d\"", "\"free-text\""),
            data.replace("launch", "launch\\u001b"),
            data.replace(READY, ""),
            data.replace(STOP, ""),
            data.repeat(512),
        ] {
            assert!(collect(invalid.as_bytes(), Path::new(PILOT), &mut Vec::new()).is_err());
        }
    }
}
