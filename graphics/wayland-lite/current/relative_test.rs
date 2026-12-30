// Retain all original relative and constraint tests, including their real peer.
include!("../tests/relative.rs");

use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Boundaries(Arc<Mutex<Vec<(WlPointer, usize)>>>);

impl Dispatch<WlPointer, Boundaries> for Client {
    fn event(
        c: &mut Self,
        pointer: &WlPointer,
        event: Pointer,
        frames: &Boundaries,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            Pointer::Frame => frames
                .0
                .lock()
                .unwrap()
                .push((pointer.clone(), c.events.len())),
            Pointer::Enter { .. } | Pointer::Leave { .. } => (),
            _ => panic!("unexpected pointer event {event:?}"),
        }
    }
}

#[test]
fn subscribed_parents_close_once_and_relock_needs_fresh_approval() {
    let (mut p, surface, _, key) = Pair::new(true, true);
    let seat = p.client.seat.as_ref().unwrap();
    let frames = Boundaries::default();
    let first = seat.get_pointer(&p.q, frames.clone());
    let second = seat.get_pointer(&p.q, frames.clone());
    let _idle = seat.get_pointer(&p.q, frames.clone());
    let manager = p.client.relative.as_ref().unwrap();
    for parent in [&first, &second, &first] {
        manager.get_relative_pointer(parent, &p.q, ());
    }
    let _lock = p.lock(&surface, &first, Lifetime::Persistent);
    assert!(p.sync().is_empty());
    p.input(key, 1, Input::Focus(true)).unwrap();
    assert_eq!(p.read(), [Enter]);
    let take = || std::mem::take(&mut *frames.0.lock().unwrap());
    assert_eq!(take().len(), 3);
    let pair = |p: &mut Pair, serial| {
        p.provider.input_relative_pair(
            Sample {
                target: key,
                serial,
                event: MOVE,
            },
            [128, -256],
        )
    };
    for (base, release) in [(2, Input::Lock(false)), (10, Input::Focus(false))] {
        assert_eq!(p.provider.pointer_lock_requested(), Some(key));
        assert!(pair(&mut p, base).is_err());
        p.input(key, base + 1, Input::Lock(true)).unwrap();
        assert_eq!(p.read(), [Locked]);
        pair(&mut p, base + 2).unwrap();
        let dual = || Dual([-1.25, 1. / 256.], [0.5, -1.]);
        assert_eq!(p.read(), [dual(), dual(), dual()]);
        assert_eq!(take(), [(first.clone(), 3), (second.clone(), 3)]);
        p.input(key, base + 3, Input::Relative { dx: 0, dy: 0 })
            .unwrap();
        assert!(p.sync().is_empty());
        assert!(take().is_empty());
        p.input(key, base + 4, release).unwrap();
        assert_eq!(p.provider.locked_pointer(), None);
        assert!(pair(&mut p, base + 5).is_err());
        if base == 2 {
            assert_eq!(p.read(), [Unlocked]);
        } else {
            assert_eq!(p.read(), [Unlocked, Leave]);
            assert_eq!(p.provider.pointer_lock_requested(), None);
            p.input(key, base + 6, Input::Focus(true)).unwrap();
            assert_eq!(p.read(), [Enter]);
            assert_eq!(p.provider.pointer_lock_requested(), Some(key));
            assert!(pair(&mut p, base + 7).is_err());
        }
    }
}
