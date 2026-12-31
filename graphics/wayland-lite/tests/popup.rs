#[path = "popup/client.rs"]
mod client;
#[path = "popup/decoration.rs"]
mod decoration;

use client::{Pair, Wire};
use cocoa_way_core::{
    Size,
    input::{Event as Input, Sample, WindowAction, WindowRequest},
    raster::MAX_POPUPS,
};
use cocoa_wayland_lite::{Event, Provider};
use std::{io::ErrorKind, os::unix::net::UnixStream};
use wayland_client::{Proxy, protocol::wl_output::Transform};
use wayland_protocols::xdg::shell::client::{
    xdg_popup::Error as PopupError,
    xdg_positioner::{Anchor, ConstraintAdjustment, Error as PositionError, Gravity},
    xdg_surface::Error as SurfaceError,
    xdg_wm_base::Error as WmError,
};

#[test]
fn explicit_once_before_dispatch_or_default_denial() {
    let (server, _peer) = UnixStream::pair().unwrap();
    let mut provider = Provider::interactive(server, |_| {}).unwrap();
    assert!(provider.enable_popups().is_err());
    provider.enable_toplevel_events().unwrap();
    assert!(provider.enable_popups().is_err());
    provider.enable_window_focus().unwrap();
    provider.enable_popups().unwrap();
    assert!(provider.enable_popups().is_err());

    let mut p = Pair::new(false);
    assert!(p.provider.enable_popups().is_err());
    let (root, _, _) = p.top();
    root.xdg.set_window_geometry(i32::MAX, i32::MAX, 1, 1);
    p.attach(&root);
    assert!(p.sync().is_empty());
    assert!(matches!(p.events()[..], [Event::Attached(_)]));
    p.position();
    p.rejected("xdg_wm_base", WmError::InvalidPositioner);
}

#[test]
fn configure_uses_snapshot_but_offsets_follow_committed_window_geometries() {
    let mut p = Pair::new(true);
    let (root, _, parent) = p.top();
    root.xdg.set_window_geometry(3, 5, 50, 40);
    root.wl.commit();
    let pos = p.position();
    pos.set_anchor(Anchor::BottomRight);
    pos.set_gravity(Gravity::BottomRight);
    pos.set_constraint_adjustment(ConstraintAdjustment::FlipX | ConstraintAdjustment::SlideY);
    pos.set_offset(-1, 2);
    let child = p.window();
    child.xdg.get_popup(Some(&root.xdg), &pos, &p.q, ());
    pos.set_size(1, 1);
    pos.destroy();
    child.wl.commit();
    let [Wire::Placement(5, 10, 8, 6), Wire::Configure(serial)] = p.sync()[..] else {
        panic!()
    };
    assert_ne!(serial, 0);
    let [Event::Created(key)] = p.events()[..] else {
        panic!()
    };
    child.xdg.ack_configure(serial);
    child.xdg.set_window_geometry(2, 4, 8, 6);
    child.wl.set_buffer_scale(2);
    p.attach(&child);
    assert!(p.sync().is_empty());
    assert!(matches!(&p.events()[..],
        [Event::Popup {key:k,parent:r,x:6,y:11,grab:false}, Event::Attached(frame)]
            if *k == key && *r == parent && frame.key == key));
    root.xdg.set_window_geometry(6, 7, 40, 30);
    p.attach(&child);
    p.sync();
    assert!(matches!(&p.events()[..], [Event::Attached(_)]));
    root.wl.commit();
    p.sync();
    assert!(matches!(p.events()[..], [Event::Popup { x: 9, y: 13, .. }]));
    child.xdg.set_window_geometry(5, 8, 8, 6);
    p.attach(&child);
    p.sync();
    assert!(matches!(
        p.events()[..],
        [Event::Popup { x: 6, y: 9, .. }, Event::Attached(_)]
    ));
}

#[test]
fn right_bottom_constraints_use_the_root_surface_even_for_submenus() {
    use ConstraintAdjustment as Adjust;
    let mut p = Pair::new(true);
    let (root, _, parent) = p.top();
    // 64x48 buffer rotated and scaled to a 24x32 logical surface. The
    // root work area in window coordinates is [-3, 21) x [-4, 28).
    root.wl.set_buffer_scale(2);
    root.wl.set_buffer_transform(Transform::_90);
    root.xdg.set_window_geometry(3, 4, 20, 26);
    root.wl.commit();
    p.sync();
    assert!(matches!(p.events()[..], [Event::Geometry { .. }]));
    let pos = p.position();
    pos.set_anchor(Anchor::BottomRight);
    pos.set_gravity(Gravity::BottomRight);
    pos.set_anchor_rect(16, 22, 2, 2);
    pos.set_constraint_adjustment(Adjust::SlideX | Adjust::SlideY);
    let menu = p.window();
    menu.xdg.get_popup(Some(&root.xdg), &pos, &p.q, ());
    menu.wl.commit();
    let [Wire::Placement(13, 22, 8, 6), Wire::Configure(serial)] = p.sync()[..] else {
        panic!()
    };
    menu.xdg.ack_configure(serial);
    menu.xdg.set_window_geometry(1, 2, 8, 6);
    p.attach(&menu);
    p.sync();
    let [
        Event::Created(key),
        Event::Popup {
            parent: root_key,
            x: 15,
            y: 24,
            ..
        },
        Event::Attached(_),
    ] = p.events()[..]
    else {
        panic!()
    };
    assert_eq!(root_key, parent);

    // Flipping to (-2,-2) fits the root but not the menu's own bounds.
    pos.set_anchor_rect(6, 4, 2, 2);
    pos.set_constraint_adjustment(Adjust::FlipX | Adjust::FlipY | Adjust::SlideX | Adjust::SlideY);
    let sub = p.window();
    sub.xdg.get_popup(Some(&menu.xdg), &pos, &p.q, ());
    sub.wl.commit();
    let [Wire::Placement(-2, -2, 8, 6), Wire::Configure(serial)] = p.sync()[..] else {
        panic!()
    };
    sub.xdg.ack_configure(serial);
    sub.xdg.set_window_geometry(2, 1, 8, 6);
    p.attach(&sub);
    p.sync();
    assert!(
        matches!(p.events()[..], [Event::Created(_), Event::Popup {parent, x:-3, y:-1, ..}, Event::Attached(_)] if parent == key)
    );
}

#[test]
fn null_buffer_ends_a_popup_without_reconfiguration() {
    let mut p = Pair::new(true);
    let (root, _, parent) = p.top();
    let (menu, role) = p.popup(&root);
    let key = p.map(&menu, parent, false);
    menu.wl.attach(None, 0, 0);
    menu.wl.commit();
    menu.wl.commit();
    assert_eq!(p.sync(), [Wire::Done(role.id().protocol_id())]);
    assert!(matches!(p.events()[..], [Event::Detached(k)] if k==key));
    p.attach(&menu);
    p.rejected("xdg_surface", SurfaceError::UnconfiguredBuffer);
}

const DOWN: Input = Input::Button {
    code: 0x110,
    down: true,
};
const PRESS: Input = Input::Key {
    code: 30,
    down: true,
    repeat: false,
};

#[test]
fn nested_pointer_and_key_grabs_close_deepest_first_and_clear_focus() {
    let mut p = Pair::new(true);
    let (root, _, parent) = p.top();
    p.input(parent, 1, Input::Focus(true));
    let [Wire::Button(button)] = p.input(parent, 2, DOWN)[..] else {
        panic!()
    };
    let (menu, role) = p.popup(&root);
    role.grab(p.seat(), button);
    let key = p.map(&menu, parent, true);
    p.input(key, 3, Input::Focus(true));
    assert_eq!(p.provider.pointer_target(), Some(key));
    let [Wire::Key(press)] = p.input(key, 4, PRESS)[..] else {
        panic!()
    };
    let (sub, nested) = p.popup(&menu);
    nested.grab(p.seat(), press);
    let subkey = p.map(&sub, key, true);
    p.input(subkey, 5, Input::Focus(true));
    assert_eq!(p.provider.keyboard_target(), Some((subkey, 5)));

    let close = WindowRequest {
        target: key,
        serial: 6,
        action: WindowAction::Close,
    };
    let resize = WindowAction::Resize(Size { w: 10, h: 10 });
    let err = p
        .provider
        .window_request(WindowRequest {
            action: resize,
            ..close
        })
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::Unsupported);
    p.provider.window_request(close).unwrap();
    assert_eq!(
        p.sync(),
        [
            Wire::Done(nested.id().protocol_id()),
            Wire::Done(role.id().protocol_id())
        ]
    );
    assert!(
        matches!(p.events()[..], [Event::Detached(a), Event::Detached(b)] if a==subkey && b==key)
    );
    assert_eq!(p.provider.pointer_target(), None);
    assert_eq!(p.provider.keyboard_target(), None);
    assert!(
        p.provider
            .input(Sample {
                target: subkey,
                serial: 7,
                event: Input::Focus(true)
            })
            .is_err()
    );
    assert_eq!(
        p.provider
            .window_request(WindowRequest { serial: 7, ..close })
            .unwrap_err()
            .kind(),
        ErrorKind::NotFound
    );
    nested.destroy();
    sub.xdg.destroy();
    sub.wl.destroy();
    role.destroy();
    menu.xdg.destroy();
    menu.wl.destroy();
    assert!(p.sync().is_empty());
    assert!(
        matches!(p.events()[..], [Event::Destroyed(a), Event::Destroyed(b)] if a==subkey && b==key)
    );
}

#[test]
fn parent_detach_or_role_loss_dismisses_children_before_parent() {
    for destroy in [false, true] {
        let mut p = Pair::new(true);
        let (root, top, parent) = p.top();
        let (menu, role) = p.popup(&root);
        let key = p.map(&menu, parent, false);
        let (sub, nested) = p.popup(&menu);
        let subkey = p.map(&sub, key, false);
        if destroy {
            top.destroy();
        } else {
            root.wl.attach(None, 0, 0);
            root.wl.commit();
        }
        assert_eq!(
            p.sync(),
            [
                Wire::Done(nested.id().protocol_id()),
                Wire::Done(role.id().protocol_id())
            ]
        );
        assert!(
            matches!(p.events()[..], [Event::Detached(a),Event::Detached(b),Event::Detached(c)]
            if (a,b,c)==(subkey,key,parent))
        );
        p.attach(&sub);
        p.rejected("xdg_surface", SurfaceError::UnconfiguredBuffer);
    }
}

#[test]
fn grab_needs_a_fresh_press_on_this_parent_and_cannot_be_replayed() {
    let mut p = Pair::new(true);
    let (root, _, parent) = p.top();
    let (other, _, _) = p.top();
    let [Wire::Enter(enter)] = p.input(parent, 1, Input::Focus(true))[..] else {
        panic!()
    };
    let [Wire::Button(old)] = p.input(parent, 2, DOWN)[..] else {
        panic!()
    };
    let [Wire::Key(press)] = p.input(parent, 3, PRESS)[..] else {
        panic!()
    };
    for (target, serial) in [(&root, 0), (&root, enter), (&root, old), (&other, press)] {
        let (window, role) = p.popup(target);
        role.grab(p.seat(), serial);
        window.wl.commit();
        assert_eq!(p.sync(), [Wire::Done(role.id().protocol_id())]);
        role.destroy();
        window.xdg.destroy();
        window.wl.destroy();
        p.sync();
        assert!(matches!(
            p.events()[..],
            [Event::Created(_), Event::Destroyed(_)]
        ));
    }
    let (menu, role) = p.popup(&root);
    role.grab(p.seat(), press);
    let key = p.map(&menu, parent, true);
    role.destroy();
    menu.xdg.destroy();
    menu.wl.destroy();
    assert!(p.sync().is_empty());
    assert!(
        matches!(p.events()[..], [Event::Detached(a), Event::Destroyed(b)] if a == key && b == key)
    );
    let (_, next) = p.popup(&root);
    next.grab(p.seat(), press);
    assert_eq!(p.sync(), [Wire::Done(next.id().protocol_id())]);
}

#[test]
fn invalid_role_order_parent_and_grab_are_protocol_errors() {
    let mut p = Pair::new(true);
    let (root, _, parent) = p.top();
    let (menu, role) = p.popup(&root);
    p.map(&menu, parent, false);
    role.grab(p.seat(), 1);
    p.rejected("xdg_popup", PopupError::InvalidGrab);

    let mut p = Pair::new(true);
    let (root, _, parent) = p.top();
    let (menu, _) = p.popup(&root);
    p.map(&menu, parent, false);
    let (_, child) = p.popup(&menu);
    child.grab(p.seat(), 1);
    p.rejected("xdg_wm_base", WmError::InvalidPopupParent);

    let mut p = Pair::new(true);
    let (root, _, parent) = p.top();
    let (menu, role) = p.popup(&root);
    p.map(&menu, parent, false);
    p.popup(&menu);
    role.destroy();
    p.rejected("xdg_wm_base", WmError::NotTheTopmostPopup);

    let mut p = Pair::new(true);
    let (root, _, _) = p.top();
    let (menu, _) = p.popup(&root);
    menu.xdg.get_toplevel(&p.q, ());
    p.rejected("xdg_surface", SurfaceError::AlreadyConstructed);

    let p = Pair::new(true);
    let root = p.window();
    root.xdg.get_toplevel(&p.q, ());
    p.popup(&root);
    p.rejected("xdg_wm_base", WmError::InvalidPopupParent);

    let p = Pair::new(true);
    p.window().xdg.get_popup(None, &p.position(), &p.q, ());
    p.rejected("xdg_wm_base", WmError::InvalidPopupParent);
}

#[test]
fn requires_ack_and_valid_bounded_placement() {
    let mut p = Pair::new(true);
    let (root, _, _) = p.top();
    let (menu, _) = p.popup(&root);
    menu.wl.commit();
    p.sync();
    p.attach(&menu);
    p.rejected("xdg_surface", SurfaceError::UnconfiguredBuffer);

    let mut p = Pair::new(true);
    let (root, _, _) = p.top();
    let (menu, _) = p.popup(&root);
    menu.wl.commit();
    let [_, Wire::Configure(serial)] = p.sync()[..] else {
        panic!()
    };
    menu.xdg.ack_configure(serial);
    menu.xdg.ack_configure(serial);
    p.rejected("xdg_surface", SurfaceError::InvalidSerial);

    let p = Pair::new(true);
    p.position().set_size(-1, 2);
    p.rejected("xdg_positioner", PositionError::InvalidInput);

    for kind in 0..4 {
        let mut p = Pair::new(true);
        let (root, _, _) = p.top();
        root.wl.set_buffer_transform(Transform::_90);
        root.wl.set_buffer_scale(2);
        root.wl.commit();
        let pos = p.wm().create_positioner(&p.q, ());
        pos.set_size(8, 6);
        match kind {
            0 => {}                                // incomplete
            1 => pos.set_anchor_rect(23, 0, 2, 1), // rotated logical width is 24
            2 => pos.set_anchor_rect(i32::MAX, 0, 1, 1),
            _ => {
                pos.set_anchor_rect(0, 0, 1, 1);
                pos.set_offset(i32::MIN, 0);
            }
        }
        p.window().xdg.get_popup(Some(&root.xdg), &pos, &p.q, ());
        p.rejected("xdg_wm_base", WmError::InvalidPositioner);
    }
}

#[test]
fn positioners_and_popup_stack_are_bounded() {
    let mut p = Pair::new(true);
    let mut positions: Vec<_> = (0..32)
        .map(|_| p.wm().create_positioner(&p.q, ()))
        .collect();
    positions.pop().unwrap().destroy();
    p.position();
    p.sync();
    p.position();
    p.rejected("xdg_wm_base", WmError::InvalidPositioner);

    let mut p = Pair::new(true);
    let (mut window, _, mut key) = p.top();
    for _ in 0..MAX_POPUPS {
        let (next, _) = p.popup(&window);
        key = p.map(&next, key, false);
        window = next;
    }
    p.popup(&window);
    p.rejected("xdg_wm_base", WmError::InvalidPopupParent);
}
