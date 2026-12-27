use super::*;
use cocoa_way_core::input::Sample;
use cocoa_wayland_lite::{Cursor, Provider, Turn, forward};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    cell::Cell,
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Stdio},
    rc::Rc,
    thread,
};

pub fn run(case: &str, display: Display<'_>, mut input: Input<'_>) {
    assert_eq!(rustix::process::getuid().as_raw(), 65534);
    let (server, client) = UnixStream::pair().unwrap();
    let mut child = Command::new("/agent")
        .arg("--client")
        .env_clear()
        .env("WAYLAND_SOCKET", "0")
        .stdin(Stdio::from(OwnedFd::from(client)))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut receipts = child.stdout.take().unwrap();
    let (out, events) = forward::queue();
    let out = Rc::new(out);
    let submit = out.clone();
    let gate = out.clone();
    let crop = matches!(case, "crop" | "held" | "merged");
    let merge = case == "merged";
    let reads = Rc::new(Cell::new((0_u64, 0_u64)));
    let measured = reads.clone();
    let mut provider = Provider::incremental(
        server,
        move |key, damage| {
            crop && if merge {
                gate.can_merge(key, damage)
            } else {
                gate.can_patch(key)
            }
        },
        move |event| {
            if let cocoa_wayland_lite::Event::Attached(frame) = &event {
                let (sum, count) = measured.get();
                measured.set((
                    sum + frame.pixels.len() as u64,
                    count + u64::from(frame.packed_damage),
                ));
            }
            submit.push(event).unwrap();
        },
    )
    .unwrap();
    thread::scope(|scope| {
        let graphics = scope.spawn(move || {
            let mut sender = forward::Sender::new(display, case != "full");
            for event in events {
                sender.forward(event).unwrap();
            }
        });
        let mut more = false;
        let mut finished = false;
        let mut received = 0;
        let mut acknowledged = 0;
        while !finished || acknowledged != EVENTS {
            let mut fds = [
                PollFd::new(&provider, PollFlags::IN),
                PollFd::new(&*input.pipe, PollFlags::IN),
                PollFd::new(&receipts, PollFlags::IN),
            ];
            let timeout = Timespec {
                tv_sec: if more { 0 } else { 10 },
                tv_nsec: 0,
            };
            let n = match poll(&mut fds, Some(&timeout)) {
                Err(rustix::io::Errno::INTR) => continue,
                other => other.unwrap(),
            };
            assert!(
                n != 0 || more,
                "event timeout: {acknowledged} client receipts"
            );
            let [wayland, controls, client] = fds.map(|fd| !fd.revents().is_empty());
            if controls && received < EVENTS {
                let sample = Sample::decode(&input.receive(1)).unwrap();
                received += 1;
                assert_eq!(sample.serial, received);
                provider.input(sample).unwrap();
                input.send(2, &received.to_le_bytes());
            }
            if !finished && (wayland || more) {
                match provider.dispatch().unwrap() {
                    Turn::Idle => more = false,
                    Turn::More => more = true,
                    Turn::Disconnected => {
                        finished = true;
                        more = false;
                    }
                    Turn::ProtocolError => panic!("client protocol error"),
                }
            }
            if client && acknowledged < EVENTS {
                let mut serial = [0; 8];
                receipts.read_exact(&mut serial).unwrap();
                acknowledged += 1;
                assert_eq!(u64::from_le_bytes(serial), acknowledged);
                assert_eq!(acknowledged, received);
                if acknowledged == 1 {
                    // The cursor request and the application receipt travel
                    // over separate FDs. Dispatch before observing the request.
                    if provider.cursor() != Cursor::Hidden {
                        more = provider.dispatch().unwrap() == Turn::More;
                    }
                    assert_eq!(provider.cursor(), Cursor::Hidden);
                }
                input.send(3, &serial);
            }
        }
        assert!(child.wait().unwrap().success());
        let skipped = out.replaced();
        drop(provider);
        drop(out);
        graphics.join().unwrap();
        assert_eq!(
            skipped,
            if case == "held" || merge {
                RESUME - HOLD - 1
            } else {
                0
            }
        );
        input.send(4, &skipped.to_le_bytes());
        let (sum, count) = reads.get();
        input.send(5, &[sum.to_le_bytes(), count.to_le_bytes()].concat());
    });
}
