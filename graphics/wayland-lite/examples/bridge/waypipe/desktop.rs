use super::*;
use cocoa_wayland_lite::{Event, Frame, Provider, Turn};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::{
    cell::RefCell,
    os::unix::net::UnixStream,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Observed {
    image: Option<Frame>,
    detached: bool,
    destroyed: bool,
}

fn dispatch(provider: &mut Provider) -> bool {
    loop {
        match provider.dispatch().unwrap() {
            Turn::More => continue,
            Turn::Idle => return true,
            Turn::Disconnected => return false,
            Turn::ProtocolError => panic!("Waypipe protocol error"),
        }
    }
}

// Host clock only. Handle callbacks while waiting for an application receipt:
// the client cannot send its receipt until we dispatch each commit.
fn wait(provider: &mut Provider, updates: &RefCell<Observed>, input: &mut File, serial: u64) {
    let mut received = serial == 0;
    let image = serial == 0 || (3..=202).contains(&serial);
    let start = Instant::now();
    while !received || (image && updates.borrow().image.is_none()) {
        let mut fds = [
            PollFd::new(&*provider, PollFlags::IN),
            PollFd::new(&*input, PollFlags::IN),
        ];
        let n = poll(
            &mut fds,
            Some(&Timespec {
                tv_sec: 8,
                tv_nsec: 0,
            }),
        )
        .unwrap();
        assert!(
            n > 0 && start.elapsed() < Duration::from_secs(12),
            "Waypipe event timeout at {serial}"
        );
        let [app, receipt] = fds.map(|f| !f.revents().is_empty());
        if app && !dispatch(provider) {
            assert_eq!(serial, EVENTS);
        }
        if receipt {
            let mut r = [0; 8];
            input.read_exact(&mut r).unwrap();
            assert_eq!(serial, u64::from_le_bytes(r));
            assert!(!received);
            received = true;
        }
    }
}

#[derive(Default)]
struct Raster {
    bytes: cocoa_wayland_lite::FramePixels,
    read: usize,
    partial: usize,
}

impl Raster {
    fn accept(&mut self, frame: Frame) {
        assert_eq!((frame.width, frame.height), (640, 360));
        self.read += frame.pixels.len();
        if frame.packed_damage {
            self.partial += 1;
            let d = frame.damage.unwrap();
            let row = d.width as usize * 4;
            assert_eq!(frame.pixels.len(), row * d.height as usize);
            for (i, src) in frame.pixels.chunks_exact(row).enumerate() {
                let start = (d.y as usize + i) * 2560 + d.x as usize * 4;
                self.bytes[start..start + row].copy_from_slice(src);
            }
        } else {
            assert_eq!(frame.pixels.len(), 360 * 2560);
            self.bytes = frame.pixels;
        }
    }

    fn check(&self, n: usize) {
        for (y, row) in self.bytes.as_chunks::<2560>().0.iter().enumerate() {
            if y == n || n == 0 || n == RESUME as usize || n == 200 {
                let expected = if y <= n { y as u8 } else { 0 };
                assert!(row.iter().all(|&b| b == expected), "Waypipe row {y} at {n}");
            }
        }
    }
}

pub fn compare(mut meta: File, mut input: File, pixels: File) {
    let mut options = std::env::args_os().skip(1);
    let Some(compare) = options.next() else {
        return;
    };
    assert_eq!(compare, "--compare-waypipe");
    let binary = options.next().unwrap();
    let (server, client) = UnixStream::pair().unwrap();
    let updates = Rc::new(RefCell::new(Observed::default()));
    let sink = updates.clone();
    let mut provider = Provider::incremental(
        server,
        |_, _| true,
        move |event| {
            let mut state = sink.borrow_mut();
            match event {
                Event::Attached(frame) => assert!(state.image.replace(frame).is_none()),
                Event::Detached(_) => state.detached = true,
                Event::Destroyed(_) => state.destroyed = true,
                _ => {}
            }
        },
    )
    .unwrap();
    let (mut child, relay) = stream::client(&binary, "reference.sock", client, pixels).unwrap();
    wait(&mut provider, &updates, &mut input, 0);
    let first = updates.borrow_mut().image.take().unwrap();
    let key = first.key;
    let mut raster = Raster::default();
    raster.accept(first);
    raster.check(0);
    let mut elapsed = vec![];
    for serial in 1..=EVENTS {
        let sample = host::input_sample(key, serial);
        let begin = Instant::now();
        provider.input(sample).unwrap();
        wait(&mut provider, &updates, &mut input, serial);
        if (3..=202).contains(&serial) {
            let frame = updates.borrow_mut().image.take().unwrap();
            assert_eq!(frame.key, key);
            raster.accept(frame);
            elapsed.push(begin.elapsed().as_nanos() as u64);
            raster.check(serial as usize - 2);
        }
    }
    while dispatch(&mut provider) {
        let mut fds = [PollFd::new(&provider, PollFlags::IN)];
        assert_ne!(
            poll(
                &mut fds,
                Some(&Timespec {
                    tv_sec: 8,
                    tv_nsec: 0
                })
            )
            .unwrap(),
            0
        );
    }
    assert!(updates.borrow().detached && updates.borrow().destroyed);
    assert!(child.0.wait().unwrap().success());
    let [sent, received] = relay.finish().unwrap().map(|t| {
        assert_eq!(t.tail, 0);
        t.bytes
    });
    for expected in [received, sent] {
        let mut total = [0; 8];
        meta.read_exact(&mut total).unwrap();
        assert_eq!(u64::from_le_bytes(total), expected);
    }
    println!("CW_WP {EVENTS} {sent} {received}");
    println!("CW_READ waypipe {} {}", raster.read, raster.partial);
    println!("CW_NS waypipe moving image {elapsed:?}");
    meta.write_all(&[1]).unwrap();
}
