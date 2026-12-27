use cocoa_way_core::{Error, Key, cursor::*};

const TARGET: Key = Key {
    id: 9,
    generation: 1,
};
const POINTER: Key = Key {
    id: 10,
    generation: 2,
};

fn report(selection: Selection, lock: Lock, applied: u64) -> Update {
    Update {
        state: State {
            target: Some(TARGET),
            selection,
            lock,
        },
        applied,
    }
}

#[test]
fn binding_does_not_conflate_input_identity_and_pixel_version() {
    let update = report(
        Selection::Surface {
            surface: POINTER,
            hotspot: (-2, 3),
        },
        Lock::Free,
        42,
    );
    let binding = Binding {
        update,
        image: 0xfeed_0001_0000_1234,
    };
    let bytes = binding.encode().unwrap();
    assert_eq!(bytes[..48], update.encode().unwrap());
    assert_eq!(bytes[48..], binding.image.to_le_bytes());
    assert_eq!(Binding::decode(&bytes).unwrap(), binding);
    let hidden = report(Selection::Hidden, Lock::Free, 42);
    let mut bad = Binding::from(hidden).encode().unwrap();
    bad[48] = 1;
    assert_eq!(Binding::decode(&bad), Err(Error::Invalid));
    assert_eq!(
        Binding {
            update: hidden,
            image: 3
        }
        .encode(),
        Err(Error::Invalid)
    );
}

#[test]
fn fixed_layout_includes_signed_logical_hotspot_but_no_pointer_position() {
    let msg = report(
        Selection::Surface {
            surface: POINTER,
            hotspot: (-3, 6),
        },
        Lock::Requested,
        19,
    );
    let bytes = msg.encode().unwrap();
    assert_eq!(
        bytes,
        [
            9, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 3, 1, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0,
            0, 0, 0, 253, 255, 255, 255, 6, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0
        ]
    );
    assert_eq!(Update::decode(&bytes), Ok(msg));
    for (index, value) in [
        (0, 0),
        (8, 0),
        (14, 1),
        (13, 3),
        (16, 9),
        (24, 0),
        (28, 2),
        (40, 0),
    ] {
        let mut malformed = bytes;
        malformed[index] = value;
        assert_eq!(Update::decode(&malformed), Err(Error::Invalid));
    }
    let named = report(Selection::Named(34), Lock::Free, 2);
    let mut bytes = named.encode().unwrap();
    assert_eq!(Update::decode(&bytes), Ok(named));
    for n in [35, 0, 255] {
        bytes[28] = n;
        assert!(Update::decode(&bytes).is_err());
    }
    assert_eq!(Update::decode(&[0; 48]).unwrap().state, State::default());
}

#[test]
fn host_never_treats_a_guest_lock_request_as_permission() {
    let mut gate = Gate::default();
    let pending = report(Selection::Named(4), Lock::Requested, 7);
    let active = report(Selection::Hidden, Lock::Active, 9);
    assert_eq!(gate.apply(pending, 7), Err(Error::Stale));
    gate.focus(Some(TARGET), 7).unwrap();
    assert_eq!(gate.authorize(TARGET, 8, true), Err(Error::Stale));
    gate.apply(pending, 7).unwrap();
    assert_eq!(gate.apply(active, 10), Err(Error::Invalid));
    assert_eq!(gate.state(), pending.state);
    gate.authorize(TARGET, 8, true).unwrap();
    assert_eq!(gate.apply(active, 8), Err(Error::Stale));
    gate.apply(active, 9).unwrap();
    gate.authorize(TARGET, 10, false).unwrap();
    assert_eq!(gate.state().lock, Lock::Free);
    assert_eq!(gate.apply(active, 10), Err(Error::Stale));
    gate.focus(None, 11).unwrap();
    gate.focus(Some(TARGET), 12).unwrap();
    assert_eq!(gate.apply(pending, 12), Err(Error::Stale));
    assert_eq!(gate.state(), State::default());
    for s in [Selection::Default, Selection::Named(6), Selection::Hidden] {
        gate.apply(report(s, Lock::Free, 12), 12).unwrap();
        assert_eq!(gate.state().selection, s);
    }
    assert_eq!(
        gate.apply(report(Selection::Hidden, Lock::Active, 13), 13),
        Err(Error::Invalid)
    );
}
