#[cfg(target_os = "macos")]
mod audiotoolbox;
pub(crate) mod pcm;

#[cfg(target_os = "macos")]
use audiotoolbox::AudioOutput;
use pcm::{BUFFER_BYTES, PcmBlock, PcmReader, STABLE_BYTES};

use crate::container_sessions::{APPLE_PUBLISH_READY_TIMEOUT, ProfileId};
use serde_json::json;
use std::collections::HashMap;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const RECONNECT_MS: [u64; 6] = [100, 200, 400, 800, 1_600, 3_200];

#[derive(Clone)]
struct AudioStatus {
    session: String,
    state: String,
    detail: String,
    bytes_played: u64,
}

static AUDIO_STATUS: OnceLock<Mutex<HashMap<ProfileId, AudioStatus>>> = OnceLock::new();

fn statuses() -> &'static Mutex<HashMap<ProfileId, AudioStatus>> {
    AUDIO_STATUS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn record_status(
    index: ProfileId,
    session: &str,
    state: &str,
    detail: impl Into<String>,
    bytes: u64,
) {
    if let Ok(mut statuses) = statuses().lock() {
        statuses.insert(
            index,
            AudioStatus {
                session: session.into(),
                state: state.into(),
                detail: detail.into(),
                bytes_played: bytes,
            },
        );
    }
}

fn clear_status(index: ProfileId) {
    if let Ok(mut statuses) = statuses().lock() {
        statuses.remove(&index);
    }
}

pub fn snapshot() -> serde_json::Value {
    let sessions =
        crate::container_sessions::inspect_sessions(&crate::container_sessions::config_path())
            .unwrap_or_default();
    let mut entries = statuses()
        .lock()
        .map(|statuses| {
            statuses
                .iter()
                .map(|(index, status)| {
                    json!({
                        "profile_id": index,
                        "session_index": sessions.iter().position(|session| session.id == *index),
                        "session": status.session,
                        "state": status.state,
                        "detail": status.detail,
                        "bytes_played": status.bytes_played,
                        "format": "s16le/48000/2",
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    entries.sort_by_key(|entry| entry["profile_id"].as_str().unwrap_or_default().to_string());
    serde_json::Value::Array(entries)
}

pub struct AudioWorker {
    index: ProfileId,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl AudioWorker {
    #[cfg(target_os = "macos")]
    pub fn start(index: ProfileId, session: String, socket: String) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        record_status(
            index,
            &session,
            "connecting",
            format!("waiting for {}", socket),
            0,
        );
        let join = thread::Builder::new()
            .name(format!("cocoa-way-audio-{}", index))
            .spawn(move || {
                let mut bytes_played = 0;
                let result =
                    run_audio_worker(index, &session, &socket, &thread_stop, &mut bytes_played);
                if let Err(error) = result {
                    if !thread_stop.load(Ordering::Relaxed) {
                        log::warn!("Audio forwarding for session #{} stopped: {}", index, error);
                        record_status(index, &session, "error", error, bytes_played);
                    }
                }
            })
            .ok();
        Self { index, stop, join }
    }

    pub fn stop(&mut self) {
        self.request_stop();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        clear_status(self.index);
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for AudioWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn audio_ready_path(socket: &str) -> PathBuf {
    Path::new(socket).with_extension("ready")
}

pub(crate) struct PublishedAudioReady(PathBuf);

impl PublishedAudioReady {
    pub(crate) fn signal(socket: &str) -> std::io::Result<Self> {
        let path = audio_ready_path(socket);
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        Ok(Self(path))
    }
}

impl Drop for PublishedAudioReady {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(target_os = "macos")]
fn run_audio_worker(
    index: ProfileId,
    session: &str,
    socket: &str,
    stop: &AtomicBool,
    bytes_played: &mut u64,
) -> Result<(), String> {
    let deadline = Instant::now() + APPLE_PUBLISH_READY_TIMEOUT + Duration::from_secs(5);
    let Some((mut stream, publisher)) = connect_audio_socket(socket, stop, deadline)? else {
        return Ok(());
    };
    let mut retries = RECONNECT_MS.into_iter();
    while !stop.load(Ordering::Relaxed) {
        stream
            .set_read_timeout(Some(Duration::from_millis(100)))
            .map_err(|error| error.to_string())?;
        record_status(
            index,
            session,
            "idle",
            "connected; waiting for guest playback",
            *bytes_played,
        );
        let before = *bytes_played;
        play_pcm_stream(index, session, stream, stop, bytes_played)?;
        if stop.load(Ordering::Relaxed) {
            break;
        }

        // The guest relay accepts a fresh peer (and starts a new parec) after
        // capture exits. A successful accept alone must not reset the budget.
        if *bytes_played - before >= STABLE_BYTES {
            retries = RECONNECT_MS.into_iter();
        }
        record_status(
            index,
            session,
            "connecting",
            "audio stream ended; reconnecting to guest relay",
            *bytes_played,
        );
        let Some(next) = reconnect_audio_socket(socket, &publisher, stop, &mut retries)? else {
            if !stop.load(Ordering::Relaxed) {
                record_status(index, session, "idle", "audio relay closed", *bytes_played);
            }
            break;
        };
        stream = next;
    }
    Ok(())
}

// The socket name can be reused on the next launch. Keep the original ready
// inode open so a removed/recreated marker can never authorize a reconnect.
fn same_publisher(path: &Path, publisher: &File) -> bool {
    let (Ok(current), Ok(original)) = (path.symlink_metadata(), publisher.metadata()) else {
        return false;
    };
    current.is_file() && current.dev() == original.dev() && current.ino() == original.ino()
}

fn connect_audio_socket(
    socket: &str,
    stop: &AtomicBool,
    deadline: Instant,
) -> Result<Option<(UnixStream, File)>, String> {
    let ready = audio_ready_path(socket);
    // Connecting before the guest listener exists can stall the sole pending
    // connection even when the host-side socket is already accepting.
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let last_error = if let Ok(marker) = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&ready)
        {
            if !same_publisher(&ready, &marker) {
                return Err("audio relay readiness changed during connection".into());
            }
            match UnixStream::connect(socket) {
                Ok(stream) if same_publisher(&ready, &marker) => return Ok(Some((stream, marker))),
                Ok(_) => return Err("audio relay closed during connection".into()),
                Err(error) => error.to_string(),
            }
        } else {
            "guest audio listener not ready".into()
        };
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out connecting to the audio socket: {}",
                last_error
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn reconnect_audio_socket(
    socket: &str,
    publisher: &File,
    stop: &AtomicBool,
    retries: &mut impl Iterator<Item = u64>,
) -> Result<Option<UnixStream>, String> {
    let ready = audio_ready_path(socket);
    let mut reason = "stream ended without sustained playback".to_string();
    while !stop.load(Ordering::Relaxed) && same_publisher(&ready, publisher) {
        let Some(ms) = retries.next() else {
            return Err(format!("audio relay reconnect limit reached: {reason}"));
        };
        let until = Instant::now() + Duration::from_millis(ms);
        while let Some(remaining) = until.checked_duration_since(Instant::now()) {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            thread::sleep(remaining.min(Duration::from_millis(50)));
        }
        if stop.load(Ordering::Relaxed) || !same_publisher(&ready, publisher) {
            return Ok(None);
        }
        match UnixStream::connect(socket) {
            Ok(stream) if same_publisher(&ready, publisher) => return Ok(Some(stream)),
            Ok(_) => return Ok(None),
            Err(error) => reason = error.to_string(),
        }
    }
    Ok(None)
}

#[cfg(target_os = "macos")]
fn play_pcm_stream(
    index: ProfileId,
    session: &str,
    mut stream: UnixStream,
    stop: &AtomicBool,
    bytes_played: &mut u64,
) -> Result<(), String> {
    let mut output = AudioOutput::new()?;
    let mut reader = PcmReader::default();
    let mut last_status_update = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        let Some(data) = output.buffer()? else {
            continue;
        };
        let block = reader.fill(&mut stream, data, stop)?;
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if block.len != 0 {
            output.enqueue(block.len)?;
            *bytes_played += block.len as u64;
        }
        let start = !output.started() && block.can_start(output.pending());
        if start {
            output.start()?;
        }
        if start
            || (output.started()
                && block.len != 0
                && last_status_update.elapsed() >= Duration::from_secs(1))
        {
            record_status(
                index,
                session,
                "playing",
                "CoreAudio 48 kHz stereo",
                *bytes_played,
            );
            last_status_update = Instant::now();
        }
        if block.eof {
            return output.drain(stop);
        }
    }
    Ok(())
}

impl PcmReader {
    fn fill(
        &mut self,
        stream: &mut impl Read,
        target: &mut [u8; BUFFER_BYTES],
        stop: &AtomicBool,
    ) -> Result<PcmBlock, String> {
        self.fill_with(target, |remaining| {
            while !stop.load(Ordering::Relaxed) {
                match stream.read(remaining) {
                    Ok(n) => return Ok(Some(n)),
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                        break;
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            ErrorKind::ConnectionReset
                                | ErrorKind::ConnectionAborted
                                | ErrorKind::BrokenPipe
                        ) =>
                    {
                        return Ok(Some(0));
                    }
                    Err(e) => return Err(format!("audio socket read failed: {e}")),
                }
            }
            Ok(None)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcm::{BUFFER_COUNT, BYTES_PER_FRAME, FRAMES_PER_BUFFER, SAMPLE_RATE};

    #[test]
    fn pcm_geometry_is_ten_milliseconds() {
        assert_eq!(BUFFER_BYTES, 1_920);
        assert_eq!(FRAMES_PER_BUFFER as f64 / SAMPLE_RATE, 0.01);
        assert_eq!(BUFFER_COUNT * FRAMES_PER_BUFFER, 3_840);
    }

    #[test]
    fn pcm_startup_preserves_full_prime_but_releases_short_streams() {
        let stop = AtomicBool::new(false);
        let mut reader = PcmReader::default();
        let mut buf = [0; BUFFER_BYTES];
        let data = [0; BUFFER_BYTES * BUFFER_COUNT];
        let mut input = data.as_slice();
        for pending in 1..=BUFFER_COUNT {
            let block = reader.fill(&mut input, &mut buf, &stop).unwrap();
            assert!(!block.eof);
            assert_eq!(block.len, BUFFER_BYTES);
            assert_eq!(block.can_start(pending), pending == BUFFER_COUNT);
        }
        let end = reader.fill(&mut input, &mut buf, &stop).unwrap();
        assert!(end.eof);
        assert!(!end.can_start(0));
        assert!(end.can_start(1)); // Exactly one full buffer, then EOF.
        let mut short = &data[..BYTES_PER_FRAME + 1];
        let block = reader.fill(&mut short, &mut buf, &stop).unwrap();
        assert!(block.eof && block.can_start(1));
        assert_eq!(block.len, BYTES_PER_FRAME);
        assert_eq!(reader.buffered_bytes(), 0);
    }

    #[test]
    fn pcm_gap_preserves_split_frames_without_inserting_silence() {
        use std::io::Write;

        let (mut tx, mut rx) = UnixStream::pair().unwrap();
        rx.set_nonblocking(true).unwrap();
        let stop = AtomicBool::new(false);
        let mut reader = PcmReader::default();
        let mut buf = [0; BUFFER_BYTES];
        tx.write_all(&[1, 2, 3]).unwrap();
        let gap = reader.fill(&mut rx, &mut buf, &stop).unwrap();
        assert!(!gap.eof && !gap.can_start(0));
        assert_eq!(gap.len, 0);
        tx.write_all(&[4, 5, 6]).unwrap();
        let first = reader.fill(&mut rx, &mut buf, &stop).unwrap();
        assert!(!first.eof && first.can_start(1));
        assert_eq!(&buf[..first.len], &[1, 2, 3, 4]);
        tx.write_all(&[7, 8, 9]).unwrap();
        drop(tx);
        let last = reader.fill(&mut rx, &mut buf, &stop).unwrap();
        assert!(last.eof);
        assert_eq!(&buf[..last.len], &[5, 6, 7, 8]);
        assert_eq!(reader.buffered_bytes(), 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn core_audio_accepts_the_forwarding_format() {
        let mut output = AudioOutput::new().unwrap();
        let len = output.buffer().unwrap().unwrap().len();
        output.enqueue(len).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires a working macOS audio output"]
    fn native_audio_drains_a_single_silent_buffer() {
        let mut output = AudioOutput::new().unwrap();
        let len = output.buffer().unwrap().unwrap().len();
        output.enqueue(len).unwrap();
        output.start().unwrap();
        output.drain(&AtomicBool::new(false)).unwrap();
        assert!(!output.started(), "drain fell back to immediate shutdown");
    }

    #[test]
    fn audio_socket_connects_only_after_the_guest_is_ready() {
        use std::os::unix::net::UnixListener;

        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let path = dir.path().join("audio.sock");
        let socket = path.to_str().unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        listener.set_nonblocking(true).unwrap();
        let stop = AtomicBool::new(false);

        let error = connect_audio_socket(socket, &stop, Instant::now()).unwrap_err();
        assert!(error.contains("guest audio listener not ready"));
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);

        let ready = PublishedAudioReady::signal(socket).unwrap();
        let (connection, publisher) = connect_audio_socket(socket, &stop, Instant::now())
            .unwrap()
            .unwrap();
        assert!(listener.accept().is_ok());
        drop(connection);
        let mut retries = [0].into_iter();
        let second = reconnect_audio_socket(socket, &publisher, &stop, &mut retries)
            .unwrap()
            .unwrap();
        assert!(listener.accept().is_ok());
        drop(second);
        assert!(reconnect_audio_socket(socket, &publisher, &stop, &mut retries).is_err());
        let mut retries = [0].into_iter();
        stop.store(true, Ordering::Relaxed);
        assert!(
            reconnect_audio_socket(socket, &publisher, &stop, &mut retries)
                .unwrap()
                .is_none()
        );
        stop.store(false, Ordering::Relaxed);
        drop(ready);
        assert!(!audio_ready_path(socket).exists());
        let _replacement = PublishedAudioReady::signal(socket).unwrap();
        assert!(
            reconnect_audio_socket(socket, &publisher, &stop, &mut retries)
                .unwrap()
                .is_none()
        );
        assert_eq!(retries.len(), 1);
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires a working macOS audio output"]
    fn native_audio_refills_the_playing_queue_from_a_socket() {
        use std::io::Write;

        let index = ProfileId::new().unwrap();
        let stop = AtomicBool::new(false);
        let (mut source, sink) = UnixStream::pair().unwrap();
        source
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        sink.set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();

        let (progressed, result) = thread::scope(|scope| {
            let worker = scope.spawn(|| {
                let mut bytes = 0;
                play_pcm_stream(index, "audio QA", sink, &stop, &mut bytes)
            });
            let writer = scope.spawn(move || {
                let silence = [0u8; BUFFER_BYTES];
                for _ in 0..200 {
                    if source.write_all(&silence).is_err() {
                        break;
                    }
                }
            });

            let deadline = Instant::now() + Duration::from_secs(4);
            let primed_bytes = (BUFFER_COUNT * BUFFER_BYTES) as u64;
            let mut progressed = false;
            while Instant::now() < deadline && !worker.is_finished() {
                progressed = statuses()
                    .lock()
                    .unwrap()
                    .get(&index)
                    .is_some_and(|status| {
                        status.state == "playing" && status.bytes_played > primed_bytes
                    });
                if progressed {
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
            stop.store(true, Ordering::Relaxed);
            let result = worker.join();
            writer.join().unwrap();
            (progressed, result)
        });

        clear_status(index);
        result.unwrap().unwrap();
        assert!(progressed, "CoreAudio never refilled its initial buffers");
    }
}

// FVPROV1 19268 W3siYm9keSI6eyJhY3Rvcl9rZXlfaWQiOiI5OWVhNjNlZmNjZmQwZmRiZDY4ZTE2ZWQ4ZjAzZDMzN2YxNWVjMmU0YTZhM2Q2NGUxMWQ3MTRlYTFlNTQyNTMzIiwiYWxnb3JpdGhtIjoiRWQyNTUxOSIsImF1dGhvciI6IkoteC1aL0NvY29hLVdheSIsImNvbnRlbnRfc2hhMjU2IjoiYTQxZWI1MDBkMjNmYTQ2YWIyY2NhYWM1MDc5MjlhZTdiMThjYzdlNjkyMzIyYjYxNTc4ODY4ZGIwODU0MjhhYiIsImNvcHlfaWQiOiJ2My4wLjAtcHJldmlldy4xIiwiY3JlYXRlZF9hdCI6IjIwMjYtMTItMzEiLCJlZGl0aW9uIjoicHJldmlldyIsImlzc3Vlcl9wb2xpY3kiOm51bGwsImtpbmQiOiJjcmVhdGUiLCJtb2RlIjoic2VsZl9zaWduIiwicGFyZW50X3ZlcnNpb24iOm51bGwsInByZXZpb3VzX3JlY29yZF9zaGEyNTYiOm51bGwsInNjaGVtYSI6ImZpbGV2ZWlsLnByb3ZlbmFuY2Uuc2lnbmF0dXJlLnYyIiwic2VxdWVuY2UiOjAsInRyYW5zZmVyX3RvX2tleV9pZCI6bnVsbCwidmVyc2lvbiI6InYzLjAuMC1wcmV2aWV3LjEiLCJ3b3JrX2lkIjoiaHR0cHM6Ly9naXRodWIuY29tL0oteC1aL2NvY29hLXdheS9zb3VyY2Uvc3JjL2F1ZGlvLnJzIn0sInNpZ25hdHVyZXMiOlt7ImtleV9pZCI6Ijk5ZWE2M2VmY2NmZDBmZGJkNjhlMTZlZDhmMDNkMzM3ZjE1ZWMyZTRhNmEzZDY0ZTExZDcxNGVhMWU1NDI1MzMiLCJwdWJsaWNfa2V5X2hleCI6ImFkYjNlMTdjZDEyZjk1NmQwMDcwZTE2NjNmNTMxNTM3ZmNlZGY3MzA4ZDAxNjU4ZmVhNDU2ZmVlYThmN2ZiYzUiLCJzaWduYXR1cmVfaGV4IjoiOWFkMzk3NzVhY2QxMjM5OWJkYzU0YzAxNzkxM2U5YTRkYTFmYjcwNTE2N2ZjMjVhNGRkMGM2YmEzOGNmNDQwNmMyMGIyZDQ2ODE0OGQxNmM3Y2JmMjIyNzk2YWM2ZjgwYTFkZTMyODMyMWY0OGNmNTFlMWUxMzdiZGE3MDVhMGQifV19XQ== FVPROV1-END
