//! Validate the muted, fixed-rate diagnostic. Never expose raw PCM, file paths
//! or an apparent speaker latency: these times end at the software sink.
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
pub(super) struct Summary {
    rate_hz: u32,
    playback: bool,
    capture: bool,
    game_frames: u64,
    paused_silence_frames: u64,
    transport_frames: u64,
    underruns: u64,
    sink_p50_ns: u64,
    sink_p95_ns: u64,
    sink_p99_ns: u64,
}

pub(super) fn check(audio: &Value) -> Option<Summary> {
    let att = &audio["attribution"];
    let guest = &audio["guest_focus"];
    let host = &audio["host_zero"];
    let src = &audio["source"];
    let sink = &audio["sink"];
    let game = att["game_frames"].as_u64()?;
    let pause = att["explicit_silence_frames"].as_u64()?;
    let frames = game.checked_add(pause)?;
    let digest = src["digest"].as_u64()?;
    let [segment] = att["segments"].as_array()?.as_slice() else {
        return None;
    };
    let first = segment["first_slot"].as_u64()?;
    let resume = segment["resume_slot"].as_u64()?;
    let [start, lost, restored] = att["requests"].as_array()?.as_slice() else {
        return None;
    };
    let p50 = sink["p50_ns"].as_u64()?;
    let p95 = sink["p95_ns"].as_u64()?;
    let p99 = sink["p99_ns"].as_u64()?;

    // This scenario deliberately loses and regains focus once. Check both
    // endpoints against the 480-frame packet grid and both stereo channels.
    if [
        "complete",
        "fixed_48k",
        "fixed_grid",
        "focus_verified",
        "format_ok",
        "frames_verified",
        "lossless",
        "muted",
        "signal",
        "rx_rate",
        "source_rate",
        "transport_includes_explicit_silence",
    ]
    .iter()
    .any(|k| audio[*k] != true)
        || audio["playback"] != false
        || audio["capture"] != false
        || audio["clock"]["missed"] != 0
        || audio["pull"]["failures"] != 0
        || audio["pull"]["skipped"] != 0
        || src["lost"] != 0
        || src["error"] != 0
        || ["lost", "error", "overflow", "underruns", "clipped", "stale"]
            .iter()
            .any(|k| sink[*k] != 0)
        || sink["digest"] != digest
        || [
            src["frames"].as_u64()?,
            src["sent"].as_u64()?,
            sink["frames"].as_u64()?,
            sink["rx"].as_u64()?,
            sink["consumed"].as_u64()?,
            att["transport_frames"].as_u64()?,
        ]
        .iter()
        .any(|&n| n != frames)
        || p50 == 0
        || p50 > p95
        || p95 > p99
        || p99 > sink["max_ns"].as_u64()?
        || audio["clock"]["steps"].as_u64()?.checked_mul(480)? != frames
        || first == 0
        || pause == 0
        || resume.checked_mul(480)? >= frames
        || resume.checked_sub(first)?.checked_mul(480)? != pause
        || segment["silent_frames"] != pause
        || start["pause"] != 0
        || start["slot"] != 0
        || lost["pause"] != 1
        || lost["slot"] != first
        || restored["pause"] != 0
        || restored["slot"] != resume
        || att["pause_at_stop"] != false
        || att["pause_exercised"] != true
        || att["all_marked_samples_zero"] != true
        || host["nonzero"] != 0
        || host["checked_samples"] != pause.checked_mul(2)?
        || guest["pauses"] != 1
        || guest["resumes"] != 2
        || [guest, host]
            .iter()
            .any(|s| s["game_frames"] != game || s["pause_frames"] != pause || s["requests"] != 3)
    {
        return None;
    }
    Some(Summary {
        rate_hz: 48_000,
        playback: false,
        capture: false,
        game_frames: game,
        paused_silence_frames: pause,
        transport_frames: frames,
        underruns: 0,
        sink_p50_ns: p50,
        sink_p95_ns: p95,
        sink_p99_ns: p99,
    })
}
