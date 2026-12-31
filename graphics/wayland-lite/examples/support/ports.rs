use cocoa_way_core::{
    raster::Channel,
    transport::{Hello, LIVE, Lane, Link, Stream},
};
use rustix::io::{FdFlags, fcntl_setfd};
use std::{
    fs::File,
    io::{Read, Write},
    os::fd::FromRawFd,
};

pub(super) type Display<'a> = Channel<&'a mut File, &'a mut File>;

pub(super) struct Input<'a> {
    pub(super) pipe: &'a mut File,
    pub(super) lane: Stream,
}

impl Input<'_> {
    pub(super) fn send(&mut self, tag: u8, data: &[u8]) {
        self.lane.send(self.pipe, tag, data).unwrap();
    }

    pub(super) fn receive<const N: usize>(&mut self, tag: u8) -> [u8; N] {
        let mut bytes = [0; N];
        let msg = self.lane.receive(self.pipe, &mut bytes).unwrap();
        assert_eq!((msg.kind, msg.length), (tag, N));
        bytes
    }
}

pub(super) fn take_ports<const COUNT: usize>() -> [File; COUNT] {
    assert!(matches!(COUNT, 3 | 4));
    // SAFETY: the dedicated launcher transfers ownership of exactly these
    // descriptors. Do not let the unprivileged application inherit any of them.
    std::array::from_fn(|i| {
        let fd = 3 + i as i32;
        let f = unsafe { File::from_raw_fd(fd) };
        fcntl_setfd(&f, FdFlags::CLOEXEC).unwrap();
        f
    })
}

#[allow(dead_code)] // the four-port fixture uses negotiate directly
pub(super) fn handshake<'a>(
    meta: &'a mut File,
    input: &'a mut File,
    pixels: &'a mut File,
) -> (Display<'a>, Input<'a>) {
    let (display, input, _) = negotiate(meta, input, pixels, LIVE);
    (display, input)
}

pub(super) fn negotiate<'a>(
    meta: &'a mut File,
    input: &'a mut File,
    pixels: &'a mut File,
    lanes: u16,
) -> (Display<'a>, Input<'a>, Link) {
    let mut bytes = [0; 24];
    #[cfg(not(target_os = "linux"))]
    let session = {
        let mut nonce = [0; 8];
        File::open("/dev/urandom")
            .unwrap()
            .read_exact(&mut nonce)
            .unwrap();
        u64::from_le_bytes(nonce).max(1)
    };
    #[cfg(target_os = "linux")]
    let session = {
        meta.read_exact(&mut bytes).unwrap();
        Hello::decode(&bytes).unwrap().session
    };
    let hello = Hello {
        session,
        lanes,
        required: lanes,
        max_chunk: 256 << 10,
    };
    meta.write_all(&hello.encode().unwrap()).unwrap();
    #[cfg(not(target_os = "linux"))]
    meta.read_exact(&mut bytes).unwrap();
    let link = hello.agree(Hello::decode(&bytes).unwrap()).unwrap();
    let display = Channel::new(link, meta, pixels).unwrap();
    let events = Input {
        pipe: input,
        lane: link.bind(Lane::Input).unwrap(),
    };
    (display, events, link)
}
