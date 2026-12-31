#[path = "popup/client.rs"]
mod client;

use client::{Pair, Wire};
use cocoa_way_core::{
    Size,
    input::{Event as Input, Sample, WindowAction, WindowRequest},
};
use cocoa_wayland_lite::{Key, Provider};
use std::os::unix::net::UnixStream;
use wayland_client::Proxy;
use wayland_protocols::xdg::shell::client::{xdg_surface::Error, xdg_toplevel::XdgToplevel};

fn enabled() -> Pair {
    Pair::setup(true, |p| p.enable_toplevel_activation().unwrap())
}

fn configure(events: &[Wire], top: &XdgToplevel, size: (i32, i32), active: bool) -> u32 {
    let [Wire::Top(id, w, h, states), Wire::Configure(serial)] = events else {
        panic!("expected one configure pair, got {events:?}")
    };
    assert_eq!(*id, top.id().protocol_id());
    assert_eq!((*w, *h), size);
    // xdg_toplevel.state.activated is a single native-endian uint32 (4).
    const ACTIVATED: [u8; 4] = 4u32.to_ne_bytes();
    assert_eq!(states.as_slice(), if active { &ACTIVATED[..] } else { &[] });
    assert_ne!(*serial, 0);
    *serial
}

fn request(p: &mut Pair, target: Key, serial: u64, action: WindowAction) {
    p.provider
        .window_request(WindowRequest {
            target,
            serial,
            action,
        })
        .unwrap();
}

#[test]
fn activation_is_separate_from_window_focus_and_opt_in_only() {
    let (server, _peer) = UnixStream::pair().unwrap();
    let mut provider = Provider::interactive(server, |_| {}).unwrap();
    assert!(provider.enable_toplevel_activation().is_err());
    provider.enable_window_focus().unwrap();
    provider.enable_toplevel_activation().unwrap();
    assert!(provider.enable_toplevel_activation().is_err());

    let mut p = Pair::new(true);
    assert!(p.provider.enable_toplevel_activation().is_err());
    let (_, _, key) = p.top();
    assert!(matches!(
        p.input(key, 1, Input::Focus(true))[..],
        [Wire::Enter(_)]
    ));
    assert_eq!(p.provider.keyboard_target(), Some((key, 1)));
    assert!(p.input(key, 2, Input::Focus(false)).is_empty());
}

#[test]
fn switching_and_leaving_configure_only_the_correct_toplevels() {
    let mut p = enabled();
    let (a, first, ka) = p.top();
    let (b, second, kb) = p.top();
    let enter = Sample {
        target: ka,
        serial: 1,
        event: Input::Focus(true),
    };
    p.provider.input_with_modifiers(enter, 0, 0, 0, 0).unwrap();
    let events = p.sync();
    let Wire::Enter(seq) = events[0] else {
        panic!()
    };
    let active = configure(&events[1..], &first, (0, 0), true);
    assert!(active > seq);
    a.xdg.ack_configure(active);
    assert!(p.sync().is_empty());
    assert!(p.provider.input(Sample { serial: 2, ..enter }).is_err());
    let events = p.input(kb, 2, Input::Focus(true));
    let Wire::Enter(seq) = events[0] else {
        panic!()
    };
    let off = configure(&events[1..3], &first, (0, 0), false);
    let on = configure(&events[3..], &second, (0, 0), true);
    assert!(active < seq && seq < off && off < on);
    a.xdg.ack_configure(off);
    b.xdg.ack_configure(on);
    assert!(p.sync().is_empty());
    let blur = configure(&p.input(kb, 3, Input::Focus(false)), &second, (0, 0), false);
    assert!(blur > on);
    b.xdg.ack_configure(blur);
    b.xdg.ack_configure(blur);
    p.rejected("xdg_surface", Error::InvalidSerial);
}

#[test]
fn host_window_mode_survives_focus_and_is_coalesced_atomically() {
    use cocoa_way_core::input::WindowMode::*;
    let mut p = enabled();
    let (root, top, k) = p.top();
    let observed = |events: &[Wire], width, flags: &[u32]| {
        let [Wire::Top(id, w, h, states), Wire::Configure(serial)] = events else {
            panic!("{events:?}")
        };
        assert_eq!(*id, top.id().protocol_id());
        assert_eq!((*w, *h), (width, 600));
        assert_eq!(
            *states,
            flags
                .iter()
                .flat_map(|s| s.to_ne_bytes())
                .collect::<Vec<_>>()
        );
        *serial
    };
    let layout = |w, m| WindowAction::Configure(Size { w, h: 600 }, m);
    top.set_fullscreen(None);
    root.xdg
        .ack_configure(configure(&p.sync(), &top, (0, 0), false));
    assert!(p.sync().is_empty());
    request(&mut p, k, 1, layout(960, Fullscreen));
    let full = observed(&p.sync(), 960, &[2]);
    assert!(matches!(
        p.input(k, 2, Input::Focus(true))[..],
        [Wire::Enter(_)]
    ));
    root.xdg.ack_configure(full);
    let active = observed(&p.sync(), 960, &[2, 4]);
    request(&mut p, k, 3, layout(750, Windowed));
    request(&mut p, k, 4, layout(900, Maximized));
    assert!(p.input(k, 5, Input::Focus(false)).is_empty());
    root.xdg.ack_configure(active);
    let zoom = observed(&p.sync(), 900, &[1]);
    root.xdg.ack_configure(zoom);
    top.set_fullscreen(None);
    let still_zoom = observed(&p.sync(), 900, &[1]);
    request(&mut p, k, 6, layout(800, Windowed));
    root.xdg.ack_configure(still_zoom);
    root.xdg
        .ack_configure(configure(&p.sync(), &top, (800, 600), false));
    assert!(p.sync().is_empty());
    request(&mut p, k, 7, layout(960, Fullscreen));
    observed(&p.sync(), 960, &[2]);
    root.wl.attach(None, 0, 0);
    root.wl.commit();
    root.wl.commit();
    configure(&p.sync(), &top, (0, 0), false);
}

#[test]
fn focus_and_resize_share_one_latest_update_until_ack() {
    let mut p = enabled();
    let (window, top, key) = p.top();
    let events = p.input(key, 1, Input::Focus(true));
    let on = configure(&events[1..], &top, (0, 0), true);
    let resize = |w| WindowAction::Resize(Size { w, h: 600 });
    for i in 1..=65 {
        request(&mut p, key, i * 2, resize(700 + i as u32));
        let events = p.input(key, i * 2 + 1, Input::Focus(i % 2 == 0));
        assert!(matches!(events[..], [] | [Wire::Enter(_)]));
    }
    request(&mut p, key, 132, WindowAction::Close);
    assert_eq!(p.sync(), [Wire::Close(top.id().protocol_id())]);
    window.xdg.ack_configure(on);
    let off = configure(&p.sync(), &top, (765, 600), false);
    assert!(off > on);
    assert!(matches!(
        p.input(key, 133, Input::Focus(true))[..],
        [Wire::Enter(_)]
    ));
    request(&mut p, key, 134, resize(800));
    window.xdg.ack_configure(off);
    let resized = configure(&p.sync(), &top, (800, 600), true);
    assert!(resized > off);
    assert!(p.input(key, 135, Input::Focus(false)).is_empty());
    assert!(matches!(
        p.input(key, 136, Input::Focus(true))[..],
        [Wire::Enter(_)]
    ));
    window.xdg.ack_configure(resized);
    assert!(p.sync().is_empty());
    top.set_maximized();
    let policy = configure(&p.sync(), &top, (0, 0), true);
    assert!(policy > resized);
    assert!(p.input(key, 137, Input::Focus(false)).is_empty());
    window.xdg.ack_configure(policy);
    assert!(configure(&p.sync(), &top, (0, 0), false) > policy);
}

#[test]
fn partial_ack_keeps_activation_deferred_and_the_limit_is_still_32() {
    let mut p = enabled();
    let (window, top, key) = p.top();
    let events = p.input(key, 1, Input::Focus(true));
    let first = configure(&events[1..], &top, (0, 0), true);
    for _ in 1..32 {
        top.set_maximized();
    }
    let events = p.sync();
    assert_eq!(events.len(), 31 * 2);
    let mut last = first;
    for pair in events.as_chunks::<2>().0 {
        let serial = configure(pair, &top, (0, 0), true);
        assert!(serial > last);
        last = serial;
    }
    assert!(p.input(key, 2, Input::Focus(false)).is_empty());
    window.xdg.ack_configure(first);
    assert!(p.sync().is_empty());
    window.xdg.ack_configure(last);
    assert!(configure(&p.sync(), &top, (0, 0), false) > last);
    for _ in 0..32 {
        top.set_maximized();
    }
    p.rejected("xdg_surface", Error::InvalidSerial);
}

#[test]
fn popup_focus_stays_on_its_root_until_the_focused_stack_closes() {
    let mut p = enabled();
    let (root, top, key) = p.top();
    let (menu, menu_role) = p.popup(&root);
    let child = p.map(&menu, key, false);
    let (sub, sub_role) = p.popup(&menu);
    let nested = p.map(&sub, child, false);
    let events = p.input(nested, 1, Input::Focus(true));
    let active = configure(&events[1..], &top, (0, 0), true);
    root.xdg.ack_configure(active);
    assert!(p.sync().is_empty());
    for (serial, target) in [(2, key), (3, child), (4, nested)] {
        assert!(matches!(
            p.input(target, serial, Input::Focus(true))[..],
            [Wire::Enter(_)]
        ));
        assert_eq!(p.provider.keyboard_target(), Some((target, serial)));
    }
    request(&mut p, child, 5, WindowAction::Close);
    let events = p.sync();
    assert_eq!(
        events[..2],
        [
            Wire::Done(sub_role.id().protocol_id()),
            Wire::Done(menu_role.id().protocol_id()),
        ]
    );
    assert!(configure(&events[2..], &top, (0, 0), false) > active);
    assert_eq!(p.provider.keyboard_target(), None);
}

#[test]
fn detach_discards_deferred_state_and_remap_needs_fresh_focus() {
    let mut p = enabled();
    let (root, top, key) = p.top();
    let events = p.input(key, 1, Input::Focus(true));
    let active = configure(&events[1..], &top, (0, 0), true);
    request(
        &mut p,
        key,
        2,
        WindowAction::Resize(Size { w: 500, h: 400 }),
    );
    root.wl.attach(None, 0, 0);
    root.wl.commit();
    assert!(p.sync().is_empty());
    assert_eq!(p.provider.keyboard_target(), None);
    root.wl.commit();
    let initial = configure(&p.sync(), &top, (0, 0), false);
    assert!(initial > active);
    root.xdg.ack_configure(initial);
    p.attach(&root);
    assert!(p.sync().is_empty());
    let events = p.input(key, 3, Input::Focus(true));
    assert!(configure(&events[1..], &top, (0, 0), true) > initial);
    top.destroy();
    assert!(p.sync().is_empty());
    assert_eq!(p.provider.keyboard_target(), None);
}

#[test]
fn root_unmap_does_not_configure_during_popup_tree_teardown() {
    let mut p = Pair::setup(true, |p| {
        p.enable_toplevel_activation().unwrap();
        p.enable_subsurfaces().unwrap();
    });
    let (root, top, key) = p.top();
    let (menu, role) = p.popup(&root);
    let child = p.map(&menu, key, false);
    let events = p.input(child, 1, Input::Focus(true));
    root.xdg
        .ack_configure(configure(&events[1..], &top, (0, 0), true));
    root.wl.attach(None, 0, 0);
    root.wl.commit();
    assert_eq!(p.sync(), [Wire::Done(role.id().protocol_id())]);
    assert_eq!(p.provider.keyboard_target(), None);
}
