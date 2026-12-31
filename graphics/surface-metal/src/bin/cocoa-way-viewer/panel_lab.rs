//! Isolated desktop QA. The operator owns the only writer and checks the
//! guest's serial transcript. No command, payload or root id comes over stdin.
use super::{Key, Notice, door::Proxy};
use std::{
    ffi::OsString,
    io::{self, Error, Read},
    os::fd::AsFd,
};

#[derive(Debug)]
pub(super) struct Ready {
    ticket: String,
    run: String,
    generation: u64,
}

fn invalid() -> Error {
    Error::other("invalid single-root desktop lab session")
}

fn read_ready(reader: impl Read) -> io::Result<Ready> {
    let mut line = String::new();
    // Require EOF, not a matching prefix. The longest message is 69 bytes.
    reader.take(70).read_to_string(&mut line)?;
    let mut parts = line.strip_suffix('\n').ok_or_else(invalid)?.split(' ');
    let (Some("READY"), Some(ticket), Some(run), Some(generation), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return Err(invalid());
    };
    if ticket.len() != 16
        || !ticket
            .bytes()
            .all(|c| matches!(c, b'0'..=b'9' | b'A'..=b'F'))
        || run.len() != 24
        || !run.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
        || generation.starts_with('0')
        || !generation.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(invalid());
    }
    Ok(Ready {
        ticket: ticket.into(),
        run: run.into(),
        generation: generation.parse().map_err(|_| invalid())?,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Desktop,
    NativeApp,
}

pub(super) fn parse(args: &[OsString]) -> io::Result<(&[OsString], Option<Mode>)> {
    let Some((flag, base)) = args.split_last() else {
        return Ok((args, None));
    };
    let mode = match flag.to_str() {
        Some("--panel-lab") => Mode::Desktop,
        Some("--panel-native-lab") => Mode::NativeApp,
        _ => return Ok((args, None)),
    };
    if base
        != [
            "run-virtio",
            "--pointer",
            "--on-demand",
            "--presentation-receipt",
        ]
    {
        return Err(Error::other(format!("unexpected arguments for {flag:?}")));
    }
    Ok((base, Some(mode)))
}

pub(super) fn start(proxy: Proxy) -> io::Result<Gate> {
    use std::os::unix::fs::FileTypeExt;
    let stdin = io::stdin();
    let pipe = std::fs::File::from(stdin.as_fd().try_clone_to_owned()?);
    // SAFETY: F_GETFL only queries the descriptor, which is open for this call.
    let flags = unsafe { libc::fcntl(libc::STDIN_FILENO, libc::F_GETFL) };
    if !pipe.metadata()?.file_type().is_fifo()
        || flags < 0
        || flags & libc::O_ACCMODE != libc::O_RDONLY
    {
        return Err(invalid());
    }
    std::thread::Builder::new()
        .name("cw-panel-ready".into())
        .spawn(move || {
            let result = match read_ready(pipe) {
                Ok(ready) => Notice::PanelReady(ready),
                Err(e) => Notice::Error(e.to_string()),
            };
            let _ = proxy.send_event(result);
        })?;
    Ok(Gate::default())
}

#[derive(Default)]
pub(super) struct Gate {
    root: Option<Key>,
    ready: Option<Ready>,
    presented: Option<(u64, f64)>,
    sent: bool,
}

impl Gate {
    pub(super) fn map(&mut self, key: Key) -> io::Result<()> {
        if self.root.is_some() || key.id == 0 || key.generation == 0 {
            return Err(invalid());
        }
        self.root = Some(key);
        Ok(())
    }

    pub(super) fn ready(&mut self, value: Ready) -> io::Result<()> {
        if self.ready.is_some() {
            return Err(invalid());
        }
        self.ready = Some(value);
        Ok(())
    }

    pub(super) fn shown(&mut self, key: Key, serial: u64, time: f64) -> io::Result<()> {
        if self.root != Some(key) || serial == 0 || !time.is_finite() || time <= 0. {
            return Err(invalid());
        }
        self.presented.get_or_insert((serial, time));
        Ok(())
    }

    pub(super) fn close(&mut self, send: impl FnOnce(Key) -> io::Result<()>) -> io::Result<()> {
        let (Some(key), Some(ready), Some((serial, time)), false) =
            (self.root, &self.ready, self.presented, self.sent)
        else {
            return Ok(());
        };
        send(key)?;
        self.sent = true;
        println!(
            "{{\"event\":\"cw_panel_close\",\"ticket\":\"{}\",\"run\":\"{}\",\"generation\":{},\"root\":{},\"root_generation\":{},\"serial\":{serial},\"presented_time\":{time},\"roots\":1,\"actions\":1}}",
            ready.ticket, ready.run, ready.generation, key.id, key.generation,
        );
        Ok(())
    }

    pub(super) fn finish(&self) -> io::Result<()> {
        self.sent.then_some(()).ok_or_else(invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOT: Key = Key {
        id: 9,
        generation: 4,
    };
    const LINE: &str = "READY 0123456789ABCDEF 0123456789abcdef01234567 12\n";

    #[test]
    fn only_dedicated_panel_invocations_can_sample_a_marker() {
        let prefix = "run-virtio --pointer --on-demand --presentation-receipt";
        let mode = |s: &str| {
            let args: Vec<_> = s.split_ascii_whitespace().map(OsString::from).collect();
            parse(&args).map(|(_, mode)| mode)
        };
        assert_eq!(mode(prefix).unwrap(), None);
        assert_eq!(
            mode(&format!("{prefix} --panel-lab")).unwrap(),
            Some(Mode::Desktop)
        );
        assert_eq!(
            mode(&format!("{prefix} --panel-native-lab")).unwrap(),
            Some(Mode::NativeApp)
        );
        for s in [
            "run-virtio",
            "run-virtio --pointer",
            "--coast-marker",
            "run-fds",
        ] {
            assert!(mode(&format!("{s} --panel-native-lab")).is_err());
        }
    }

    #[test]
    fn one_record_only() {
        assert_eq!(read_ready(LINE.as_bytes()).unwrap().generation, 12);
        for s in [
            LINE.repeat(2),
            LINE.trim_end().to_owned(),
            LINE.to_ascii_lowercase(),
            LINE.to_ascii_uppercase(),
            LINE.replace("12\n", "0\n"),
            LINE.replace("12\n", "+1\n"),
            LINE.replace("12\n", "012\n"),
            LINE.replace("12\n", "18446744073709551616\n"),
            LINE.replace(" ", "  "),
            format!("{}{}", LINE, "x".repeat(1000)),
        ] {
            assert!(read_ready(s.as_bytes()).is_err());
        }
    }

    #[test]
    fn same_live_root_in_either_order() -> io::Result<()> {
        for first in [true, false] {
            let mut state = Gate::default();
            if first {
                state.ready(read_ready(LINE.as_bytes())?)?;
                state.map(ROOT)?;
            } else {
                state.map(ROOT)?;
                state.shown(ROOT, 1, 8.)?;
            }
            state.close(|_| panic!("early"))?;
            assert!(state.finish().is_err());
            if first {
                state.shown(ROOT, 1, 8.)?;
            } else {
                state.ready(read_ready(LINE.as_bytes())?)?;
            }
            state.close(|k| {
                assert_eq!(k, ROOT);
                Ok(())
            })?;
            state.shown(ROOT, 2, 9.)?;
            state.close(|_| panic!("duplicate"))?;
            state.finish()?;
            assert!(state.map(ROOT).is_err());
            assert!(state.ready(read_ready(LINE.as_bytes())?).is_err());
        }
        Ok(())
    }

    #[test]
    fn no_receipt_on_stale_missing_or_unqueued() -> io::Result<()> {
        let mut state = Gate::default();
        state.map(ROOT)?;
        state.ready(read_ready(LINE.as_bytes())?)?;
        assert!(
            state
                .shown(
                    Key {
                        generation: 5,
                        ..ROOT
                    },
                    1,
                    8.
                )
                .is_err()
        );
        assert!(state.shown(ROOT, 0, 8.).is_err());
        for time in [0., -1., f64::NAN, f64::INFINITY] {
            assert!(state.shown(ROOT, 1, time).is_err());
        }
        state.close(|_| panic!("invalid"))?;
        state.shown(ROOT, 1, 8.)?;
        assert!(state.close(|_| Err(invalid())).is_err());
        assert!(state.finish().is_err());
        Ok(())
    }
}
