use cocoa_way_core::*;

fn k(id: u64) -> Key {
    Key::new(id, 1).unwrap()
}
fn size() -> Size {
    Size { w: 641, h: 479 }
}
fn window(id: u64) -> State {
    let mut s = State::window(1, size(), 150).unwrap();
    s.buffer = Some(k(id));
    s
}
fn descriptor() -> Buffer {
    Buffer {
        pixels: size().scaled(150).unwrap(),
        stride: 4096,
        format: Format::Xrgb8888,
        storage: Storage::SharedRegion,
    }
}
fn scene() -> Scene {
    let mut s = Scene::new(7, 1).unwrap();
    for i in 1..=4 {
        s.register(k(i), descriptor()).unwrap();
    }
    s.create(k(1), Source::Wayland, Role::Window, None).unwrap();
    s.create(
        k(2),
        Source::Wayland,
        Role::Subsurface { synchronized: true },
        Some(k(1)),
    )
    .unwrap();
    s.create(
        k(3),
        Source::Wayland,
        Role::Subsurface {
            synchronized: false,
        },
        Some(k(2)),
    )
    .unwrap();
    s
}

#[test]
fn pending_is_not_committed_and_a_bad_group_changes_nothing() {
    let mut s = scene();
    for i in 1..=3 {
        s.stage(k(i), window(i), Damage::Full, Some(i)).unwrap()
    }
    s.commit(&[k(3)]).unwrap();
    assert!(s.current(k(3)).is_none());
    assert_eq!(s.commit(&[k(1), k(7)]), Err(Error::Stale));
    assert!(s.current(k(1)).is_none());
    s.commit(&[k(1)]).unwrap();
    assert!(s.current(k(2)).is_none());
    assert_eq!(s.current(k(3)), Some(&window(3)));
    let first = s.begin(1).unwrap().unwrap();
    assert_eq!(first.layers.len(), 1);
    assert_eq!(
        s.finish(first.ticket, Outcome::Copied).unwrap().callbacks,
        vec![(k(1), 1)]
    );
    s.commit(&[k(2)]).unwrap();
    assert!(s.begin(1).unwrap().is_none());
    s.commit(&[k(1)]).unwrap();
    let second = s.begin(1).unwrap().unwrap();
    assert_eq!(second.layers.len(), 3);
    assert_eq!(
        s.finish(second.ticket, Outcome::Copied).unwrap().callbacks,
        vec![(k(2), 2), (k(3), 3)]
    );
    assert!(s.begin(1).unwrap().is_none());
}

#[test]
fn buffer_survives_teardown_and_ticket_is_session_scoped() {
    let mut s = scene();
    s.stage(k(1), window(1), Damage::Full, Some(4)).unwrap();
    s.commit(&[k(1)]).unwrap();
    let f = s.begin(1).unwrap().unwrap();
    assert_eq!(s.destroy(k(1)).unwrap(), vec![k(1), k(2), k(3)]);
    s.retire(k(1)).unwrap();
    assert!(s.collect_releases().is_empty());
    assert_eq!(s.reset(9), Err(Error::Busy));
    assert_eq!(
        s.create(k(1), Source::Remote, Role::Window, None),
        Err(Error::Stale)
    );
    let fresh = Key::new(1, 2).unwrap();
    s.register(fresh, descriptor()).unwrap();
    s.create(fresh, Source::Remote, Role::Window, None).unwrap();
    assert_eq!(
        s.stage(fresh, window(1), Damage::Full, None),
        Err(Error::Stale)
    );
    assert_eq!(
        s.finish(
            Ticket {
                session: 9,
                ..f.ticket
            },
            Outcome::Copied
        ),
        Err(Error::Stale)
    );
    assert_eq!(
        s.finish(f.ticket, Outcome::Presented { host_ns: 0 }),
        Err(Error::Invalid)
    );
    assert!(
        s.finish(f.ticket, Outcome::Presented { host_ns: 9 })
            .unwrap()
            .callbacks
            .is_empty()
    );
    assert_eq!(s.collect_releases(), vec![k(1)]);
    assert!(s.collect_releases().is_empty());
    assert_eq!(s.reset(8).unwrap().len(), 4);
    assert_eq!(s.surface_count(), 0);
    assert_eq!(s.finish(f.ticket, Outcome::Copied), Err(Error::Stale));
}

#[test]
fn backlog_is_bounded_without_losing_damage_or_frame_callbacks() {
    let mut s = scene();
    s.stage(k(1), window(1), Damage::Full, None).unwrap();
    s.commit(&[k(1)]).unwrap();
    let first = s.begin(1).unwrap().unwrap();
    for i in 1..=200 {
        s.stage(
            k(1),
            window(1 + i % 4),
            Damage::Pixels(vec![Rect {
                x: i as i32,
                y: 0,
                w: 1,
                h: 1,
            }]),
            Some(i),
        )
        .unwrap();
        s.commit(&[k(1)]).unwrap();
        assert_eq!(s.begin(1).unwrap_err(), Error::Busy);
    }
    assert_eq!(s.queued_frames(), 1);
    s.finish(first.ticket, Outcome::Copied).unwrap();
    let next = s.begin(1).unwrap().unwrap();
    assert_eq!(next.layers[0].damage, Damage::Full);
    let receipt = s.finish(next.ticket, Outcome::Discarded).unwrap();
    assert_eq!(
        receipt.callbacks,
        (1..=200).map(|i| (k(1), i)).collect::<Vec<_>>()
    );
    let redraw = s.begin(1).unwrap().unwrap();
    assert_eq!(redraw.layers[0].damage, Damage::Full);
    assert!(
        s.finish(redraw.ticket, Outcome::Copied)
            .unwrap()
            .callbacks
            .is_empty()
    );
}

#[test]
fn fractional_scale_hit_test_visibility_and_display_migration() {
    let mut s = scene();
    assert_eq!(window(1).pixels, Size { w: 802, h: 599 });
    let mut top = window(1);
    top.origin = (-11, -4);
    top.input = Some(vec![Rect {
        x: 10,
        y: 10,
        w: 10,
        h: 10,
    }]);
    s.stage(k(1), top.clone(), Damage::Full, None).unwrap();
    s.commit(&[k(1)]).unwrap();
    assert_eq!(s.hit_test(1, 0, 0), None);
    assert_eq!(s.hit_test(1, 0, 6), Some(k(1)));
    assert_eq!(s.hit_test(1, 9, 6), None);
    top.display = 2;
    s.stage(k(1), top.clone(), Damage::Pixels(vec![]), None)
        .unwrap();
    s.commit(&[k(1)]).unwrap();
    assert_eq!(s.pending_displays().collect::<Vec<_>>(), vec![1, 2]);
    assert!(s.begin(1).unwrap().unwrap().layers.is_empty());
    assert_eq!(s.begin(2).unwrap().unwrap().layers.len(), 1);
    top.visibility = Visibility::Occluded;
    s.stage(k(1), top, Damage::Full, None).unwrap();
    s.commit(&[k(1)]).unwrap();
    assert_eq!(s.hit_test(2, 0, 6), None);
}

#[test]
fn clip_does_not_wrap_on_untrusted_edges() {
    assert_eq!(
        Rect {
            x: i32::MIN,
            y: -299,
            w: u32::MAX,
            h: u32::MAX
        }
        .clip(size()),
        Some(size().rect())
    );
    assert_eq!(
        Rect {
            x: i32::MAX,
            y: 0,
            w: 1,
            h: 1
        }
        .clip(size()),
        None
    );
    assert_eq!(
        Buffer {
            stride: 0,
            ..descriptor()
        }
        .byte_len(),
        Err(Error::Invalid)
    );
    assert_eq!(
        Buffer {
            stride: u32::MAX,
            ..descriptor()
        }
        .byte_len(),
        Err(Error::Capacity)
    );
}
