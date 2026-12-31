#![cfg(feature = "std")]

use cocoa_way_core::{
    Format, Key, Size, Source,
    raster::{Change, Channel, Popup, Receiver},
    transport::{Device, Hello, LIVE, Lane, Link, POPUPS, TOPLEVELS, WINDOW_ACTIONS},
    wire::{Commit, MAX_LEN},
};
use std::io::{self, Cursor, Read, Write};

struct Duplex {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}
impl Duplex {
    fn new(input: Vec<u8>) -> Self {
        Self {
            input: Cursor::new(input),
            output: Vec::new(),
        }
    }
}
impl Read for Duplex {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        self.input.read(dst)
    }
}
impl Write for Duplex {
    fn write(&mut self, src: &[u8]) -> io::Result<usize> {
        self.output.write(src)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn link() -> Link {
    let hello = Hello {
        session: 7,
        lanes: LIVE,
        required: LIVE,
        max_chunk: 4096,
    };
    hello.agree(hello).unwrap()
}

const SURFACE: Key = Key {
    id: 8,
    generation: 1,
};

fn full() -> Vec<u8> {
    sized(64, 17)
}

fn sized(w: u32, h: u32) -> Vec<u8> {
    let mut c = Commit::detach(7, 9, SURFACE);
    c.buffer = Some(Key {
        id: 1,
        generation: 1,
    });
    c.pixels = Size { w, h };
    c.logical = c.pixels;
    c.scale_120 = 120;
    c.full = true;
    let mut buf = [0; MAX_LEN];
    let n = c.encode(&[], &mut buf).unwrap();
    buf[..n].to_vec()
}

fn credit(serial: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    link()
        .bind(Lane::Surface)
        .unwrap()
        .send(&mut bytes, 5, &serial.to_le_bytes())
        .unwrap();
    bytes
}
const PIXELS: [u8; 4352] = [76; 64 * 17 * 4];

#[cfg(feature = "app-slot")]
#[test]
fn slot_delivery_is_bound_to_one_credit_and_falls_back_at_both_limits() {
    use cocoa_way_core::raster::slot::{Capacity, Slot};
    use std::{
        num::NonZeroU64,
        sync::{Arc, Mutex},
    };

    let id = NonZeroU64::new(1234).unwrap();
    for (cap, w, h, staged) in [
        (Capacity::Small, 64, 17, false),
        (Capacity::Small, 64, 64, true),
        (Capacity::Small, 640, 360, true),
        (Capacity::Small, 512, 512, false),
        (Capacity::Hd, 1920, 1080, true),
    ] {
        let image: Vec<u8> = (0..w * h * 4).map(|i| (i % 251) as u8).collect();
        let cell = Arc::new(Mutex::new(Vec::new()));
        let dst = cell.clone();
        let mut meta = Duplex::new(credit(9));
        let mut pixels = Vec::new();
        let mut sender = Channel::new(link(), &mut meta, &mut pixels)
            .unwrap()
            .with_slot(Slot::writer(id, cap, move |serial, bytes| {
                assert!(staged);
                assert_eq!(serial, 9);
                dst.lock().unwrap().extend_from_slice(bytes);
                Ok(())
            }));
        sender
            .transfer(&sized(w, h), 0, Some(Format::Argb8888), &image)
            .unwrap();
        drop(sender);
        assert_eq!(pixels.len() == 56, staged);
        assert_eq!(
            cell.lock().unwrap().len(),
            if staged { image.len() } else { 0 }
        );
        for accepted in [true, false] {
            let mut control = Duplex::new(meta.output.clone());
            let mut rx = Receiver::new(7, image.len()).unwrap();
            rx.create(SURFACE, Source::Wayland).unwrap();
            let src = cell.clone();
            let key = if accepted {
                id
            } else {
                NonZeroU64::new(5678).unwrap()
            };
            let mut ch = Channel::new(link(), &mut control, pixels.as_slice())
                .unwrap()
                .with_slot(Slot::reader(key, cap, move |serial, out| {
                    assert!(staged && accepted);
                    assert_eq!(serial, 9);
                    out.copy_from_slice(&src.lock().unwrap());
                    Ok(())
                }));
            let result = ch.receive(&mut rx, Source::Wayland, |_, rx| {
                assert_eq!(rx.image(SURFACE).unwrap().bytes(), &image);
                Ok(())
            });
            drop(ch);
            if !staged || accepted {
                result.unwrap();
                assert_eq!(control.output, credit(9));
            } else {
                assert!(result.is_err());
                assert!(rx.image(SURFACE).is_none());
                assert!(control.output.is_empty());
            }
        }
    }
}

#[test]
fn window_roles_are_negotiated_and_end_with_the_generation() {
    let h = Hello {
        session: 7,
        lanes: LIVE | TOPLEVELS,
        required: LIVE | TOPLEVELS,
        max_chunk: 4096,
    };
    let old = Hello {
        lanes: LIVE,
        required: LIVE,
        ..h
    };
    assert!(h.agree(old).is_err());
    let new = h.agree(h).unwrap();
    let mut meta = Duplex::new(vec![]);
    let mut ch = Channel::new(link(), &mut meta, Vec::new()).unwrap();
    assert_eq!(
        ch.toplevel(SURFACE).unwrap_err().kind(),
        io::ErrorKind::Unsupported
    );
    assert!(meta.output.is_empty());
    let next = Key {
        generation: 2,
        ..SURFACE
    };
    let mut tx = Channel::new(new, &mut meta, Vec::new()).unwrap();
    tx.create(SURFACE).unwrap();
    tx.toplevel(SURFACE).unwrap();
    tx.destroy(SURFACE).unwrap();
    tx.create(next).unwrap();
    tx.toplevel(SURFACE).unwrap();
    for mode in [new, link()] {
        let mut ch = Channel::new(mode, Duplex::new(meta.output.clone()), io::empty()).unwrap();
        let mut rx = Receiver::new(7, 1).unwrap();
        let mut step = |r: &mut Receiver| ch.receive(r, Source::Wayland, |c, _| Ok(c));
        assert_eq!(step(&mut rx).unwrap(), Change::Created(SURFACE));
        assert!(!rx.is_toplevel(SURFACE));
        if mode == new {
            assert_eq!(step(&mut rx).unwrap(), Change::Toplevel(SURFACE));
            assert!(rx.is_toplevel(SURFACE));
            assert_eq!(step(&mut rx).unwrap(), Change::Destroyed(SURFACE));
            assert_eq!(step(&mut rx).unwrap(), Change::Created(next));
        }
        assert!(step(&mut rx).is_err());
        assert!(!rx.is_toplevel(SURFACE) && !rx.is_toplevel(next));
    }
}

#[test]
fn menu_handshake_cannot_enable_clipboard_or_downgrade() {
    for mode in [
        Device::Basic,
        Device::Icons,
        Device::Text,
        Device::Menus,
        Device::MenusText,
    ] {
        assert_eq!(Device::parse(mode.greeting()).unwrap(), mode);
        assert_eq!(mode.required() & Lane::Clipboard.bit() != 0, mode.text());
    }
    assert!(Device::parse(b"CWT1_OTHER\n").is_err());
    let h = Hello {
        session: 7,
        lanes: LIVE | TOPLEVELS | POPUPS,
        required: LIVE,
        max_chunk: 4096,
    };
    assert!(h.encode().is_err());
    let old = Hello {
        lanes: LIVE | TOPLEVELS | WINDOW_ACTIONS,
        ..h
    };
    let new = Hello {
        lanes: old.lanes | POPUPS,
        required: LIVE | POPUPS,
        ..old
    };
    assert!(new.agree(old).is_err());
    assert!(new.agree(new).unwrap().popups());
}

#[test]
fn popups_follow_real_mapped_parents_not_reused_ids_or_icon_surfaces() {
    let h = Hello {
        session: 7,
        lanes: LIVE | TOPLEVELS | WINDOW_ACTIONS | POPUPS,
        required: LIVE,
        max_chunk: 4096,
    };
    let ext = h.agree(h).unwrap();
    let menu = Key {
        id: 9,
        generation: 1,
    };
    let placement = Popup {
        parent: SURFACE,
        x: -15,
        y: 2,
        grab: true,
    };
    let mut old = Channel::new(link(), Duplex::new(Vec::new()), Vec::new()).unwrap();
    assert_eq!(
        old.popup(menu, placement).unwrap_err().kind(),
        io::ErrorKind::Unsupported
    );
    let mut control = Duplex::new(credit(9));
    let mut pixels = Vec::new();
    let mut tx = Channel::new(ext, &mut control, &mut pixels).unwrap();
    tx.create(SURFACE).unwrap();
    tx.toplevel(SURFACE).unwrap();
    tx.transfer(&full(), 0, Some(Format::Xrgb8888), &PIXELS)
        .unwrap();
    tx.create(menu).unwrap();
    assert!(tx.popup(SURFACE, placement).is_err());
    assert!(
        tx.popup(
            menu,
            Popup {
                x: i32::MIN,
                ..placement
            }
        )
        .is_err()
    );
    tx.popup(menu, placement).unwrap();
    let moved = Popup { x: 22, ..placement };
    tx.popup(menu, moved).unwrap();
    tx.destroy(SURFACE).unwrap();
    let next = Key {
        generation: 2,
        ..SURFACE
    };
    tx.create(next).unwrap();
    tx.toplevel(next).unwrap();
    tx.popup(menu, placement).unwrap();
    for corrupt in [false, true] {
        let mut data = control.output.clone();
        if corrupt {
            // The second placement cannot silently change the original grab.
            let i = data
                .windows(8)
                .position(|p| p == [22, 0, 0, 0, 2, 0, 0, 0])
                .unwrap();
            data[i + 8] = 0;
        }
        let mut rx = Receiver::new(7, PIXELS.len()).unwrap();
        let mut ch = Channel::new(ext, Duplex::new(data), &pixels[..]).unwrap();
        let mut step = |r: &mut Receiver| ch.receive(r, Source::Wayland, |change, _| Ok(change));
        for _ in 0..4 {
            step(&mut rx).unwrap();
        }
        assert_eq!(step(&mut rx).unwrap(), Change::Popup(menu, placement));
        assert!(!rx.is_toplevel(menu));
        if !corrupt {
            assert_eq!(step(&mut rx).unwrap(), Change::Popup(menu, moved));
            assert_eq!(step(&mut rx).unwrap(), Change::Destroyed(SURFACE));
            assert_eq!(step(&mut rx).unwrap(), Change::Created(next));
            assert_eq!(step(&mut rx).unwrap(), Change::Toplevel(next));
        }
        assert!(step(&mut rx).is_err());
        assert_eq!(
            rx.popup(menu),
            Some(if corrupt { placement } else { moved })
        );
    }
}

#[test]
fn wrong_or_missing_credit_terminates_the_sender() {
    for feedback in [vec![], credit(8), credit(10)] {
        let mut meta = Duplex::new(feedback);
        let mut ch = Channel::new(link(), &mut meta, Vec::new()).unwrap();
        assert!(
            ch.transfer(&full(), 0, Some(Format::Argb8888), &PIXELS)
                .is_err()
        );
        let before = ch.counts();
        assert!(ch.destroy(SURFACE).is_err());
        assert_eq!(before, ch.counts());
    }
}

#[cfg(feature = "frame-lease")]
#[test]
fn short_band_does_not_publish_a_spare_or_retire_the_previous_lease() {
    struct Pool;
    impl cocoa_way_core::raster::ReceiveStorage<Vec<u8>> for Pool {
        fn allocate(&mut self, _: usize, _: bool) -> Vec<u8> {
            panic!("contiguous update should use the spare")
        }
        fn spare(&mut self, base: &Vec<u8>, busy: bool, band: bool) -> Option<Vec<u8>> {
            assert!(!busy && band);
            Some(vec![0xAA; base.len()])
        }
    }
    let mut packet = [0; MAX_LEN];
    let mut c = Commit::decode(&full()).unwrap().commit;
    c.serial += 1;
    c.full = false;
    let band = cocoa_way_core::Rect {
        x: 0,
        y: 2,
        w: 64,
        h: 12,
    };
    let n = c.encode(&[band], &mut packet).unwrap();
    let mut meta = Duplex::new(credit(10));
    let mut bytes = vec![];
    let format = Some(Format::Argb8888);
    Channel::new(link(), &mut meta, &mut bytes)
        .unwrap()
        .transfer(&packet[..n], 9, format, &[7; 64 * 12 * 4])
        .unwrap();
    bytes.pop();
    let mut rx = Receiver::new(7, PIXELS.len()).unwrap();
    rx.create(SURFACE, Source::Wayland).unwrap();
    rx.offer(&full(), 0, format)
        .unwrap()
        .accept(PIXELS.to_vec())
        .unwrap();
    let lease = rx.image(SURFACE).unwrap().lease();
    let mut reply = Duplex::new(meta.output);
    let mut lane = Channel::new(link(), &mut reply, &bytes[..]).unwrap();
    assert!(
        lane.receive_into::<(), _>(&mut rx, Source::Wayland, Pool, |_, _| unreachable!())
            .is_err()
    );
    assert_eq!(lease.acquire().unwrap().bytes(), &PIXELS);
    assert_eq!(rx.image(SURFACE).unwrap().serial, 9);
    assert!(reply.output.is_empty());
}

#[cfg(all(feature = "app-slot", feature = "frame-lease"))]
#[test]
fn managed_slot_snapshot_preserves_borders_and_rejects_incomplete_reads() {
    use cocoa_way_core::raster::slot::{Capacity, Slot};
    use std::num::NonZeroU64;

    #[derive(Clone, Copy)]
    enum Case {
        Direct,
        BadNotice(usize),
        Interrupted,
        NoSpare,
        Unmanaged,
        PlainReader,
    }
    impl cocoa_way_core::raster::ReceiveStorage<Vec<u8>> for Case {
        fn allocate(&mut self, len: usize, replaces: bool) -> Vec<u8> {
            assert!(matches!(
                self,
                Self::NoSpare | Self::Unmanaged | Self::PlainReader
            ));
            assert!(!replaces);
            vec![0; len]
        }
        fn spare(&mut self, base: &Vec<u8>, busy: bool, large: bool) -> Option<Vec<u8>> {
            assert!(!busy);
            assert_eq!(large, !matches!(self, Self::Unmanaged | Self::PlainReader));
            (large && !matches!(self, Self::NoSpare)).then(|| vec![0xaa; base.len()])
        }
    }

    let hello = Hello {
        lanes: LIVE | TOPLEVELS | Device::ManagedSlot.required(),
        required: LIVE,
        session: 7,
        max_chunk: 4096,
    };
    let managed = hello.agree_device(hello, Device::ManagedSlot).unwrap();
    let id = NonZeroU64::new(1234).unwrap();
    let format = Some(Format::Xrgb8888);
    let full = sized(128, 80);
    let base: Vec<_> = (0..128 * 80 * 4).map(|i| (i % 127) as u8).collect();
    let mut c = Commit::decode(&full).unwrap().commit;
    c.serial = 10;
    c.full = false;
    // Exactly half the image, with different borders on all four sides.
    let rect = cocoa_way_core::Rect {
        x: 13,
        y: 5,
        w: 80,
        h: 64,
    };
    let mut packet = [0; MAX_LEN];
    let n = c.encode(&[rect], &mut packet).unwrap();
    let payload: Vec<_> = (0..80 * 64 * 4).map(|i| (i % 251) as u8).collect();
    let mut expected = base.clone();
    for (y, src) in payload.chunks_exact(80 * 4).enumerate() {
        let at = ((y + 5) * 128 + 13) * 4;
        expected[at..at + src.len()].copy_from_slice(src);
    }
    let mut meta = Duplex::new(credit(10));
    let mut pixels = vec![];
    Channel::new(managed, &mut meta, &mut pixels)
        .unwrap()
        .with_slot(Slot::writer(id, Capacity::Managed, |_, _| Ok(())))
        .transfer(&packet[..n], 9, format, &payload)
        .unwrap();

    for case in [
        Case::Direct,
        Case::BadNotice(0),
        Case::BadNotice(8),
        Case::BadNotice(16),
        Case::Interrupted,
        Case::NoSpare,
        Case::Unmanaged,
        Case::PlainReader,
    ] {
        let mut notice = pixels.clone();
        if let Case::BadNotice(offset) = case {
            notice[32 + offset] ^= 1;
        }
        let mut rx = Receiver::new(7, base.len()).unwrap();
        rx.create(SURFACE, Source::Wayland).unwrap();
        rx.offer(&full, 0, format)
            .unwrap()
            .accept(base.clone())
            .unwrap();
        let lease = rx.image(SURFACE).unwrap().lease();
        let src = payload.clone();
        let read = move |serial: u64, rows: cocoa_way_core::raster::slot::Rows<'_>| {
            assert!(!matches!(case, Case::BadNotice(_)));
            assert_eq!(serial, 10);
            assert_eq!(rows.payload_len(), src.len());
            let mut rows = rows.into_rows();
            if matches!(case, Case::NoSpare | Case::Unmanaged) {
                assert_eq!(rows.len(), 1);
                rows.next().unwrap().copy_from_slice(&src);
                return Ok(());
            }
            assert_eq!(rows.len(), 64);
            for (row, packed) in rows.zip(src.chunks_exact(80 * 4)) {
                assert!(row.iter().all(|&b| b == 0xaa));
                row.copy_from_slice(packed);
                if matches!(case, Case::Interrupted) {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
            Ok(())
        };
        let slot = if matches!(case, Case::PlainReader) {
            let src = payload.clone();
            Slot::reader(id, Capacity::Managed, move |_, dst| {
                dst.copy_from_slice(&src);
                Ok(())
            })
        } else {
            Slot::row_reader(id, read)
        };
        let mut reply = Duplex::new(meta.output.clone());
        let mode = if matches!(case, Case::Unmanaged) {
            link()
        } else {
            managed
        };
        let mut lane = Channel::new(mode, &mut reply, notice.as_slice())
            .unwrap()
            .with_slot(slot);
        let result = lane.receive_into(&mut rx, Source::Wayland, case, |change, _| Ok(change));
        let image = rx.image(SURFACE).unwrap();
        if matches!(case, Case::BadNotice(_) | Case::Interrupted) {
            assert!(result.is_err());
            assert_eq!(image.serial, 9);
            assert_eq!(image.bytes(), base);
            assert_eq!(lease.acquire().unwrap().bytes(), base);
            assert!(reply.output.is_empty());
        } else {
            assert_eq!(result.unwrap(), Change::Updated(c));
            assert_eq!(image.serial, 10);
            assert_eq!(image.bytes(), expected);
            assert_eq!(reply.output, credit(10));
        }
    }
}

#[test]
fn partial_payload_never_enters_the_receiver_or_returns_credit() {
    let mut meta = Duplex::new(credit(9));
    let mut pixels = Vec::new();
    let mut sender = Channel::new(link(), &mut meta, &mut pixels).unwrap();
    sender
        .transfer(&full(), 0, Some(Format::Argb8888), &PIXELS)
        .unwrap();
    for n in [0, 4096, 4128, pixels.len() - 1, pixels.len()] {
        let mut control = Duplex::new(meta.output.clone());
        let mut rx = Receiver::new(7, PIXELS.len()).unwrap();
        rx.create(SURFACE, Source::Wayland).unwrap();
        let mut ch = Channel::new(link(), &mut control, &pixels[..n]).unwrap();
        let result = ch.receive(&mut rx, Source::Wayland, |_, rx| {
            assert_eq!(n, pixels.len());
            assert_eq!(rx.image(SURFACE).unwrap().bytes(), &PIXELS);
            Ok(())
        });
        if n == pixels.len() {
            result.unwrap();
            assert_eq!(control.output, credit(9));
        } else {
            assert!(result.is_err());
            assert!(rx.image(SURFACE).is_none());
            assert_eq!(rx.resident_bytes(), 0);
            assert!(
                ch.receive::<()>(&mut rx, Source::Wayland, |_, _| unreachable!())
                    .is_err()
            );
            assert!(control.output.is_empty());
        }
    }
}
