use super::{
    FRAMES, KEYS, Sample,
    ports::{Display, Input},
};
use cocoa_way_core::{
    Source,
    input::Event,
    raster::{Change, Receiver},
};
use std::time::Instant;

pub fn run(mut display: Display<'_>, mut input: Input<'_>) {
    let mut rx = Receiver::new(display.session(), 250 * 250 * 4).unwrap();
    let key = display
        .receive(&mut rx, Source::Wayland, |change, _| {
            let Change::Created(k) = change else {
                panic!("expected a toplevel")
            };
            Ok(k)
        })
        .unwrap();
    let mut content = None;
    #[cfg(all(target_os = "macos", feature = "preview"))]
    let mut preview = super::preview::Preview::requested(false);
    #[cfg(all(target_os = "macos", feature = "metal-check"))]
    let mut metal = super::metal::Check::new();
    let mut changed = 0;
    let mut events = 0;
    let mut duration = 0;
    let key_event = |code, down| Event::Key {
        code,
        down,
        repeat: false,
    };
    for frame in 1..=FRAMES {
        display
            .receive(&mut rx, Source::Wayland, |change, rx| {
                let Change::Updated(update) = change else {
                    panic!("missing frame {frame}")
                };
                assert_eq!(update.surface, key);
                assert_eq!((update.pixels.w, update.pixels.h), (250, 250));
                assert_eq!(update.full, frame == 1);
                rx.copy_frame(|scene, images| {
                    assert_eq!(scene.layers.len(), 1);
                    let image = images.image(key).unwrap();
                    #[cfg(all(target_os = "macos", feature = "preview"))]
                    if let Some(view) = &mut preview {
                        view.draw(frame, image.into(), &scene.layers[0].damage, None);
                    }
                    #[cfg(all(target_os = "macos", feature = "metal-check"))]
                    metal.verify(frame, image, &scene.layers[0].damage);
                    let bytes = image.bytes();
                    assert_eq!(bytes.len(), 250 * 250 * 4);
                    let fingerprint = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .step_by(251)
                        .fold(0_u64, |v, p| {
                            v.rotate_left(5) ^ u64::from(u32::from_le_bytes(*p))
                        });
                    changed += u64::from(
                        content
                            .replace(fingerprint)
                            .is_some_and(|old| old != fingerprint),
                    );
                    Ok(())
                })
                .unwrap()
                .unwrap();
                if frame == FRAMES {
                    // The graphics worker is blocked on this ACK. The client
                    // should still receive the key and exit before we release it.
                    let begin = Instant::now();
                    for (idx, event) in [
                        Event::Focus(true),
                        key_event(30, true),
                        key_event(30, false),
                        key_event(1, true),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let sample = Sample {
                            target: key,
                            serial: idx as u64 + 1,
                            event,
                        };
                        input.send(1, &sample.encode());
                        assert_eq!(u64::from_le_bytes(input.receive(2)), sample.serial);
                    }
                    events = u64::from_le_bytes(input.receive(3));
                    duration = begin.elapsed().as_nanos();
                }
                Ok(())
            })
            .unwrap();
    }
    assert!((FRAMES + 1..=FRAMES + 3).contains(&events));
    for _ in FRAMES + 1..events {
        display
            .receive(&mut rx, Source::Wayland, |change, _| {
                match change {
                    Change::Updated(c) if c.buffer.is_none() => assert_eq!(c.surface, key),
                    Change::Destroyed(k) => assert_eq!(k, key),
                    _ => panic!("unexpected event during shutdown"),
                }
                Ok(())
            })
            .unwrap();
    }
    // An abrupt Wayland disconnect need not contain an explicit destroy.
    if rx.image(key).is_some() {
        rx.destroy(key).unwrap();
    }
    assert_eq!(rx.resident_bytes(), 0);
    assert!(changed > 0, "the image never changed");
    #[cfg(all(target_os = "macos", feature = "preview"))]
    if let Some(view) = &preview {
        view.report();
    }
    #[cfg(all(target_os = "macos", feature = "metal-check"))]
    metal.report();
    println!("CW_WESTON {FRAMES} {changed} {KEYS} {duration} {events}");
}
