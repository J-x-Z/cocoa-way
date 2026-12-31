//! Clipboard is neither a graphics credit nor an input event. The lane worker
//! may wait on a lazy data source; the Wayland thread only handles small jobs.
use super::Port;
use cocoa_way_core::{
    clipboard::{Channel, Focus, LIMIT, PNG_LIMIT, Reply, Request, valid, valid_png},
    transport::Link,
};
use cocoa_wayland_lite::Provider;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    io::{self, ErrorKind, Read, Write},
    os::{fd::AsFd, unix::net::UnixStream},
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(2);

struct Job {
    focus: Focus,
    deadline: Instant,
    // After a deferred application response, confirm the same keyboard focus
    // is still live. No clipboard bytes are needed for this second check.
    request: Option<Request>,
    done: SyncSender<Answer>,
}

enum Answer {
    Ok,
    Read(UnixStream),
    Absent,
}

pub struct Clipboard {
    signal: UnixStream,
    jobs: Receiver<Job>,
    flush: Option<(Job, Answer)>,
}

impl Clipboard {
    pub fn start(link: Link, port: Port) -> io::Result<Self> {
        let monitor = port.as_fd().try_clone_to_owned()?;
        let mut channel = Channel::new(link, port)?;
        let (signal, mut wake) = UnixStream::pair()?;
        signal.set_nonblocking(true)?;
        wake.set_write_timeout(Some(WAIT))?;
        let (tx, jobs) = sync_channel::<Job>(1);
        thread::Builder::new()
            .name("cw-clipboard".into())
            .spawn(move || {
                loop {
                    // No idle timeout. Closing the dispatch end releases this worker.
                    let mut fds = [
                        PollFd::new(&monitor, PollFlags::IN),
                        PollFd::new(&wake, PollFlags::IN),
                    ];
                    match poll(&mut fds, None) {
                        Err(rustix::io::Errno::INTR) => continue,
                        Err(_) => break,
                        _ if !fds[1].revents().is_empty()
                            || !fds[0].revents().contains(PollFlags::IN) =>
                        {
                            break;
                        }
                        _ => {}
                    }
                    let result = channel.respond(|focus, request| {
                        let mut submit = |request| {
                            let (done, wait) = sync_channel(1);
                            let deadline = Instant::now() + WAIT;
                            tx.try_send(Job {
                                focus,
                                request,
                                done,
                                deadline,
                            })
                            .ok()?;
                            wake.write_all(&[1]).ok()?;
                            wait.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                                .ok()
                        };
                        let png = matches!(request, Request::FetchPng);
                        match submit(Some(request)) {
                            Some(Answer::Ok) => Reply::Accepted,
                            Some(Answer::Read(socket)) if png => {
                                match read_until(socket, Instant::now() + WAIT, PNG_LIMIT) {
                                    Some(data)
                                        if valid_png(&data)
                                            && matches!(submit(None), Some(Answer::Ok)) =>
                                    {
                                        Reply::Png(data)
                                    }
                                    _ => Reply::Unavailable,
                                }
                            }
                            Some(Answer::Read(socket)) => match read_text(socket) {
                                Some(s) if matches!(submit(None), Some(Answer::Ok)) => {
                                    Reply::Text(s)
                                }
                                _ => Reply::Unavailable,
                            },
                            _ => Reply::Unavailable,
                        }
                    });
                    if result.is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            signal,
            jobs,
            flush: None,
        })
    }

    pub fn watch<'a>(&'a self, socket: &'a UnixStream) -> PollFd<'a> {
        if self.flush.is_some() {
            PollFd::new(socket, PollFlags::OUT)
        } else {
            PollFd::new(&self.signal, PollFlags::IN)
        }
    }

    pub fn dispatch(&mut self, provider: &mut Provider) -> io::Result<()> {
        if let Some((job, answer)) = self.flush.take() {
            // On WouldBlock the FD/offer has already been queued. Repeating the
            // action could cancel the selection twice or duplicate a send.
            match provider.flush_peer() {
                Err(e) if e.kind() == ErrorKind::WouldBlock => self.flush = Some((job, answer)),
                Err(e) => return Err(e),
                Ok(()) => {
                    let f = job.focus;
                    let live = provider.keyboard_target() == Some((f.target, f.entered));
                    let _ = job
                        .done
                        .try_send(if live { answer } else { Answer::Absent });
                }
            }
            return Ok(());
        }
        self.signal.read_exact(&mut [0])?;
        let mut job = self.jobs.try_recv().map_err(|_| ErrorKind::BrokenPipe)?;
        // Never apply a request abandoned in the queue by a timed-out worker.
        let f = job.focus;
        let answer = if Instant::now() < job.deadline
            && provider.keyboard_target() == Some((f.target, f.entered))
        {
            match job.request.take() {
                None => Answer::Ok,
                Some(request @ (Request::Fetch | Request::FetchPng)) => {
                    let (reader, output) = UnixStream::pair()?;
                    let queued = if matches!(request, Request::FetchPng) {
                        provider.request_guest_png(f.target, output.as_fd())
                    } else {
                        provider.request_guest_text(f.target, output.as_fd())
                    };
                    match queued {
                        Ok(true) => Answer::Read(reader),
                        Err(e) if e.kind() == ErrorKind::WouldBlock => {
                            self.flush = Some((job, Answer::Read(reader)));
                            return Ok(());
                        }
                        _ => Answer::Absent,
                    }
                }
                Some(request) => {
                    let result = match request {
                        Request::Offer(text) => provider.offer_host_text(f.target, &text),
                        Request::OfferPng(data) => provider.offer_host_png(f.target, &data),
                        _ => unreachable!(),
                    };
                    match result {
                        Ok(()) => Answer::Ok,
                        Err(e) if e.kind() == ErrorKind::WouldBlock => {
                            self.flush = Some((job, Answer::Ok));
                            return Ok(());
                        }
                        Err(_) => Answer::Absent,
                    }
                }
            }
        } else {
            Answer::Absent
        };
        let _ = job.done.try_send(answer);
        Ok(())
    }
}

fn read_text(source: UnixStream) -> Option<String> {
    String::from_utf8(read_until(source, Instant::now() + WAIT, LIMIT)?)
        .ok()
        .filter(|s| valid(s))
}

fn read_until(mut source: UnixStream, until: Instant, limit: usize) -> Option<Vec<u8>> {
    // A closed peer may still have queued bytes. Darwin can reject changes
    // to SO_RCVTIMEO after that close, before we have drained through EOF.
    source.set_nonblocking(true).ok()?;
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let remaining = until.checked_duration_since(Instant::now())?;
        let n = match source.read(&mut buf) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                let mut fds = [PollFd::new(&source, PollFlags::IN)];
                let wait = Timespec::try_from(remaining).ok()?;
                match poll(&mut fds, Some(&wait)) {
                    Err(rustix::io::Errno::INTR) => continue,
                    Ok(1) => continue, // Includes a hangup. Drain or observe EOF.
                    _ => return None,
                }
            }
            Err(_) => return None,
            Ok(0) => break,
            Ok(n) => n,
        };
        if n > limit - data.len() {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lazy_source_requires_eof_even_when_text_is_available() {
        let (reader, mut writer) = UnixStream::pair().unwrap();
        writer.write_all(b"partial").unwrap();
        assert_eq!(
            read_until(reader, Instant::now() + Duration::from_millis(20), LIMIT),
            None
        );
        let (reader, mut writer) = UnixStream::pair().unwrap();
        writer.write_all(b"complete").unwrap();
        drop(writer);
        assert_eq!(read_text(reader).as_deref(), Some("complete"));
    }

    #[test]
    fn lazy_source_needs_a_valid_complete_bounded_value() {
        for (bytes, accept) in [
            (vec![], false),
            (vec![b'x'; LIMIT], true),
            (vec![b'x'; LIMIT + 1], false),
            (b"x\0y".to_vec(), false),
            (vec![0xc3], false),
        ] {
            let (reader, mut writer) = UnixStream::pair().unwrap();
            let written = thread::spawn(move || writer.write_all(&bytes));
            assert_eq!(read_text(reader).is_some(), accept);
            written.join().unwrap().unwrap();
        }
    }
}
