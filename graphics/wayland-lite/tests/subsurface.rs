#[path = "subsurface/client.rs"]
mod client;
#[path = "subsurface/viewport.rs"]
mod viewport;

use client::{BG, Pair};
use cocoa_wayland_lite::{Damage, Event};
use std::os::unix::fs::FileExt;
use wayland_client::protocol::{
    wl_subcompositor::Error as SubError, wl_subsurface::Error as StackError,
};
use wayland_protocols::xdg::shell::client::xdg_wm_base::Error as WmError;

const R: u32 = 0xffff0000;
const G: u32 = 0xff00ff00;
const B: u32 = 0xff0000ff;

#[test]
fn packed_root_damage_survives_release_and_later_composition() {
    let mut p = Pair::incremental(|_, _| true);
    let root = p.top();
    root.wl.frame(&p.q, "patch");
    root.wl.damage_buffer(1, 0, 1, 2);
    let (id, file) = p.paint(&root.wl, 3, &[BG, 0x8012ff34, BG, BG, G, BG]);
    let events = p.sync();
    let [Event::Attached(f)] = &events[..] else {
        panic!("expected one patch: {events:?}");
    };
    assert_eq!(f.key, root.key);
    assert_eq!((f.width, f.height), (3, 2));
    assert!(f.packed_damage && f.viewport.is_none());
    assert_eq!(
        f.damage,
        Some(Damage {
            x: 1,
            y: 0,
            width: 1,
            height: 2,
        })
    );
    assert_eq!(f.pixels, client::argb(&[0x80128034, G]));
    assert_eq!(p.releases(id), 1);
    file.write_all_at(&[0; 24], 0).unwrap();
    assert!(p.done().is_empty());
    assert!(p.provider.frame_ready(root.key).unwrap());
    assert!(!p.provider.frame_ready(root.key).unwrap());
    assert!(p.sync().is_empty());
    assert_eq!(p.done(), ["patch"]);

    let (child, _) = p.child(&root);
    p.paint(&child.wl, 1, &[B]);
    root.wl.commit();
    p.image(&root, [B, 0x80128034, BG, BG, G, BG]);
    assert_eq!(p.releases(id), 1);
}

#[test]
#[cfg(feature = "layer-lease")]
fn repeated_client_area_skips_the_border_only_with_a_stable_parent() {
    let mut p = Pair::incremental(|_, d| d.x == 3);
    let root = p.top();
    let (child, role) = p.child(&root);
    let mut layer = vec![G; 256 * 128];
    let border = vec![B; 262 * 136];
    role.set_position(3, 5);
    p.paint(&child.wl, 256, &layer);
    p.paint(&root.wl, 262, &border);
    let image = |p: &mut Pair| {
        let mut events = p.sync();
        assert_eq!(events.len(), 1);
        let Event::Attached(f) = events.pop().unwrap() else {
            panic!()
        };
        assert_eq!(f.key, root.key);
        f
    };
    let first = image(&mut p);
    assert!(!first.packed_damage);
    assert_eq!(&first.pixels[..4], &B.to_ne_bytes());
    layer.fill(R);
    let (buf, file) = p.paint(&child.wl, 256, &layer);
    root.wl.commit();
    let patch = image(&mut p);
    assert!(patch.packed_damage && patch.pixels.shared());
    assert_eq!(
        patch.damage,
        Some(Damage {
            x: 3,
            y: 5,
            width: 256,
            height: 128
        })
    );
    assert_eq!((patch.width, patch.height), (262, 136));
    assert_eq!(p.releases(buf), 1);
    file.write_all_at(&[0; 16], 0).unwrap();
    assert_eq!(patch.pixels, client::argb(&layer));
    // A new parent or a translucent child needs regular composition.
    p.paint(&child.wl, 256, &layer);
    p.paint(&root.wl, 262, &vec![G; 262 * 136]);
    let replaced = image(&mut p);
    assert!(!replaced.packed_damage);
    assert_eq!(&replaced.pixels[..4], &G.to_ne_bytes());
    layer[0] = 0;
    p.paint(&child.wl, 256, &layer);
    root.wl.commit();
    let transparent = image(&mut p);
    assert!(!transparent.packed_damage);
    let i = (5 * 262 + 3) * 4;
    assert_eq!(&transparent.pixels[i..i + 4], &G.to_ne_bytes());
    // Moving exposes a column; repeated updates at x=4 are refused by the gate.
    layer[0] = B;
    role.set_position(4, 5);
    for _ in 0..2 {
        p.paint(&child.wl, 256, &layer);
        root.wl.commit();
        let moved = image(&mut p);
        assert!(!moved.packed_damage);
        assert_eq!(&moved.pixels[i..i + 4], &G.to_ne_bytes());
        assert_eq!(&moved.pixels[i + 4..i + 8], &B.to_ne_bytes());
    }
    role.set_position(3, 5);
    p.paint(&child.wl, 256, &layer);
    root.wl.commit();
    assert!(!image(&mut p).packed_damage);
    p.paint(&child.wl, 256, &vec![B; 256 * 129]);
    root.wl.commit();
    assert!(!image(&mut p).packed_damage);
    role.destroy();
    let gone = image(&mut p);
    assert!(!gone.packed_damage);
    assert_eq!(gone.pixels, client::argb(&vec![G; 262 * 136]));
}

#[test]
fn queue_refusal_and_child_transitions_require_a_complete_root() {
    let mut p = Pair::incremental(|_, d| d.x != 0);
    let root = p.top();
    root.wl.damage_buffer(0, 0, 1, 1);
    p.paint(&root.wl, 3, &[R, BG, BG, BG, BG, BG]);
    p.image(&root, [R, BG, BG, BG, BG, BG]);

    let (child, role) = p.child(&root);
    p.paint(&child.wl, 1, &[B]);
    root.wl.damage_buffer(1, 0, 1, 1);
    p.paint(&root.wl, 3, &[R, G, BG, BG, BG, BG]);
    p.image(&root, [B, G, BG, BG, BG, BG]);

    // Unlink and attach in the same dispatch: the receiver still sees blue.
    role.destroy();
    root.wl.damage_buffer(2, 1, 1, 1);
    p.paint(&root.wl, 3, &[R, G, BG, BG, BG, R]);
    p.image(&root, [R, G, BG, BG, BG, R]);
}

#[test]
fn changing_or_removing_a_viewport_cannot_forward_source_damage() {
    let mut p = Pair::incremental(|_, _| true);
    let root = p.top();
    let view = p.viewport(&root.wl);
    view.set_source(1., 0., 1., 2.);
    root.wl.damage_buffer(1, 0, 1, 1);
    p.paint(&root.wl, 3, &[BG, R, BG, BG, BG, BG]);
    let events = p.sync();
    let [Event::Attached(f)] = &events[..] else {
        panic!("expected one projected image: {events:?}");
    };
    assert!(!f.packed_damage && f.viewport.is_some());
    assert_eq!(f.pixels, client::argb(&[R, BG]));

    view.destroy();
    root.wl.damage_buffer(2, 1, 1, 1);
    p.paint(&root.wl, 3, &[BG, R, BG, BG, BG, G]);
    p.image(&root, [BG, R, BG, BG, BG, G]);
}

#[test]
fn stationary_pointer_gets_motion_when_origin_changes_even_during_grab() {
    use client::Pointer::*;
    use cocoa_way_core::input::{Event as I, Sample};
    let mut p = Pair::interactive();
    let root = p.top();
    let (child, role) = p.child(&root);
    p.paint(&child.wl, 2, &[R, G]);
    root.wl.commit();
    p.image(&root, [R, G, BG, BG, BG, BG]);
    let send = |p: &mut Pair, serial, event| {
        p.provider
            .input(Sample {
                target: root.key,
                serial,
                event,
            })
            .unwrap();
        p.pointer()
    };
    assert_eq!(
        send(&mut p, 1, I::Focus(true)),
        [Enter(child.key.id as u32, 0, 0)]
    );
    role.set_position(-1, 0);
    root.wl.commit();
    p.image(&root, [G, BG, BG, BG, BG, BG]);
    assert_eq!(p.pointer(), [Motion(1, 0)]);
    assert_eq!(
        send(
            &mut p,
            2,
            I::Button {
                code: 272,
                down: true
            }
        ),
        [Button(true)]
    );
    role.set_position(0, 0);
    root.wl.commit();
    p.image(&root, [R, G, BG, BG, BG, BG]);
    assert_eq!(p.pointer(), [Motion(0, 0)]);
    assert_eq!(
        send(
            &mut p,
            3,
            I::Button {
                code: 272,
                down: false
            }
        ),
        [Button(false)]
    );
}

#[test]
fn reattaching_a_branch_cannot_resurrect_detached_grandchildren() {
    for captured in [false, true] {
        let mut p = Pair::open(true, false);
        let root = p.top();
        let (middle, role) = p.child(&root);
        let (leaf, _) = p.child(&middle);
        p.paint(&leaf.wl, 1, &[R]);
        p.paint(&middle.wl, 1, &[B]);
        root.wl.commit();
        p.image(&root, [R, BG, BG, BG, BG, BG]);
        leaf.wl.attach(None, 0, 0);
        leaf.wl.commit();
        if captured {
            middle.wl.commit();
        }
        role.destroy();
        p.image(&root, [BG; 6]);
        let _role = p.role(&middle.wl, &root.wl);
        p.paint(&middle.wl, 1, &[G]);
        root.wl.commit();
        p.image(&root, [G, BG, BG, BG, BG, BG]);
    }
}

#[test]
fn closing_sibling_roles_only_rasters_the_final_result_in_a_turn() {
    let mut p = Pair::open(true, false);
    let root = p.top();
    let (a, r1) = p.child(&root);
    let (b, r2) = p.child(&root);
    p.paint(&a.wl, 1, &[R]);
    p.paint(&b.wl, 1, &[B]);
    r2.set_position(1, 0);
    root.wl.commit();
    p.image(&root, [R, B, BG, BG, BG, BG]);
    r1.destroy();
    r2.destroy();
    p.image(&root, [BG; 6]);
}

#[test]
fn parent_commit_cannot_capture_a_later_grandchild_update() {
    let mut p = Pair::open(true, false);
    let root = p.top();
    let (middle, _) = p.child(&root);
    let (leaf, _) = p.child(&middle);
    p.paint(&leaf.wl, 1, &[R]);
    p.paint(&middle.wl, 2, &[B, B]);
    leaf.wl.frame(&p.q, "later");
    p.paint(&leaf.wl, 1, &[G]);
    root.wl.commit();
    p.image(&root, [R, B, BG, BG, BG, BG]);
    assert!(p.done().is_empty());
    root.wl.commit();
    p.quiet();
    middle.wl.commit();
    root.wl.commit();
    p.image(&root, [G, B, BG, BG, BG, BG]);
    assert_eq!(p.done(), ["later"]);
}

#[test]
fn input_region_snapshot_local_coordinates_and_grab_follow_applied_order() {
    use client::Pointer::*;
    use cocoa_way_core::input::{Event as I, Sample};
    let mut p = Pair::interactive();
    let root = p.top();
    let (child, role) = p.child(&root);
    role.set_position(1, 0);
    let region = p.region();
    region.add(0, 0, 2, 1);
    region.subtract(0, 0, 1, 1);
    child.wl.set_input_region(Some(&region));
    region.add(0, 0, 1, 1);
    region.destroy();
    p.paint(&child.wl, 2, &[R, G]);
    root.wl.commit();
    p.image(&root, [BG, R, G, BG, BG, BG]);
    let id = root.key.id as u32;
    let sub = child.key.id as u32;
    assert!(
        p.provider
            .input(Sample {
                target: child.key,
                serial: 1,
                event: I::Focus(true)
            })
            .is_err()
    );
    let send = |p: &mut Pair, serial, event| {
        p.provider
            .input(Sample {
                target: root.key,
                serial,
                event,
            })
            .unwrap();
        p.pointer()
    };
    assert_eq!(send(&mut p, 2, I::Focus(true)), [Enter(id, 0, 0)]);
    assert_eq!(send(&mut p, 3, I::Absolute { x: 1, y: 0 }), [Motion(1, 0)]);
    assert_eq!(
        send(&mut p, 4, I::Absolute { x: 2, y: 0 }),
        [Leave(id), Enter(sub, 1, 0), Motion(1, 0)]
    );
    assert_eq!(
        send(
            &mut p,
            5,
            I::Button {
                code: 272,
                down: true
            }
        ),
        [Button(true)]
    );
    assert_eq!(send(&mut p, 6, I::Absolute { x: 0, y: 1 }), [Motion(-1, 1)]);
    assert_eq!(
        send(
            &mut p,
            7,
            I::Button {
                code: 272,
                down: false
            }
        ),
        [Button(false), Leave(sub), Enter(id, 0, 1)]
    );
    child.wl.set_input_region(None);
    child.wl.commit();
    role.set_position(0, 1);
    assert!(p.pointer().is_empty());
    root.wl.commit();
    p.image(&root, [BG, BG, BG, R, G, BG]);
    assert_eq!(p.pointer(), [Leave(id), Enter(sub, 0, 0)]);
    role.destroy();
    p.image(&root, [BG; 6]);
    assert_eq!(p.pointer(), [Leave(sub), Enter(id, 0, 1)]);
}

#[test]
fn subcompositor_is_absent_without_explicit_opt_in_before_dispatch() {
    let mut p = Pair::open(false, false);
    assert!(p.provider.enable_subsurfaces().is_err());
    p.top();
}

#[test]
fn default_sync_publishes_only_the_root_and_preserves_released_pixels() {
    let mut p = Pair::open(true, false);
    let root = p.top();
    let (child, role) = p.child(&root);
    role.set_position(1, 1);
    child.wl.frame(&p.q, "child");
    let (id, file) = p.paint(&child.wl, 2, &[R, G]);
    p.quiet();
    // Early release is legal, but the producer can then overwrite both pixels.
    if p.releases(id) == 1 {
        file.write_all_at(&[0; 8], 0).unwrap();
    }
    root.wl.commit();
    p.image(&root, [BG, BG, BG, BG, R, G]);
    assert_eq!(p.releases(id), 1);
    assert_eq!(p.done(), ["child"]);

    p.paint(&root.wl, 3, &[B; 6]);
    p.image(&root, [B, B, B, B, R, G]);
    assert!(p.done().is_empty());
    assert_eq!(p.releases(id), 1);
}

#[test]
fn paced_callback_is_not_eligible_while_the_mapped_child_update_is_cached() {
    let mut p = Pair::open(true, true);
    let root = p.top();
    let (child, _) = p.child(&root);
    p.paint(&child.wl, 1, &[R]);
    root.wl.commit();
    p.image(&root, [R, BG, BG, BG, BG, BG]);

    child.wl.frame(&p.q, "redraw");
    p.paint(&child.wl, 1, &[G]);
    p.quiet();
    assert!(p.provider.waiting_frames().next().is_none());
    assert!(!p.provider.frame_ready(root.key).unwrap());
    assert!(!p.provider.frame_ready(child.key).unwrap());
    p.quiet();
    root.wl.commit();
    p.image(&root, [G, BG, BG, BG, BG, BG]);
    assert!(p.done().is_empty());
    let waiting: Vec<_> = p.provider.waiting_frames().collect();
    let [key] = waiting[..] else {
        panic!("expected one redraw credit: {waiting:?}");
    };
    assert!(key == root.key || key == child.key);
    assert!(p.provider.frame_ready(key).unwrap());
    assert!(!p.provider.frame_ready(key).unwrap());
    assert!(p.sync().is_empty());
    assert_eq!(p.done(), ["redraw"]);
}

#[test]
fn synchronized_ancestor_overrides_a_desynchronized_grandchild() {
    let mut p = Pair::open(true, false);
    let root = p.top();
    let (middle, parent_role) = p.child(&root);
    let (leaf, leaf_role) = p.child(&middle);
    parent_role.set_position(1, 1);
    leaf_role.set_position(1, 0);
    leaf_role.set_desync();
    p.paint(&leaf.wl, 1, &[B]);
    p.paint(&middle.wl, 2, &[R, R]);
    p.quiet();
    root.wl.commit();
    p.image(&root, [BG, BG, BG, BG, R, B]);

    leaf.wl.frame(&p.q, "leaf");
    p.paint(&leaf.wl, 1, &[G]);
    p.quiet();
    middle.wl.commit();
    p.quiet();
    root.wl.commit();
    p.image(&root, [BG, BG, BG, BG, R, G]);
    assert_eq!(p.done(), ["leaf"]);
}

#[test]
fn set_desync_applies_cached_state_without_another_commit() {
    let mut p = Pair::open(true, false);
    let root = p.top();
    let (child, role) = p.child(&root);
    p.paint(&child.wl, 1, &[R]);
    root.wl.commit();
    p.image(&root, [R, BG, BG, BG, BG, BG]);

    child.wl.frame(&p.q, "cached");
    p.paint(&child.wl, 1, &[G]);
    p.quiet();
    role.set_desync();
    p.image(&root, [G, BG, BG, BG, BG, BG]);
    assert_eq!(p.done(), ["cached"]);
    p.paint(&child.wl, 1, &[B]);
    p.image(&root, [B, BG, BG, BG, BG, BG]);
    role.set_sync();
    p.paint(&child.wl, 1, &[R]);
    p.quiet();
    // A replacement parent buffer and its cached child are one publication.
    p.paint(&root.wl, 3, &[G; 6]);
    p.image(&root, [R, G, G, G, G, G]);
}

#[test]
fn desync_keeps_position_and_stacking_pending_until_parent_commit() {
    let mut p = Pair::open(true, false);
    let root = p.top();
    let (a, role) = p.child(&root);
    let (b, other) = p.child(&root);
    other.set_position(1, 0);
    p.paint(&a.wl, 2, &[R, R]);
    p.paint(&b.wl, 1, &[B]);
    root.wl.commit();
    p.image(&root, [R, B, BG, BG, BG, BG]);

    role.set_desync();
    role.set_position(1, 1);
    role.set_position(1, 0);
    role.place_above(&b.wl);
    p.paint(&a.wl, 2, &[G, R]);
    p.image(&root, [G, B, BG, BG, BG, BG]);
    root.wl.commit();
    p.image(&root, [BG, G, R, BG, BG, BG]);
    role.place_below(&root.wl);
    p.quiet();
    root.wl.commit();
    p.image(&root, [BG, B, BG, BG, BG, BG]);
}

#[test]
fn null_attachment_waits_for_parent_but_destroy_unmaps_immediately() {
    let mut p = Pair::open(true, false);
    let root = p.top();
    let (child, role) = p.child(&root);
    p.paint(&child.wl, 1, &[R]);
    root.wl.commit();
    p.image(&root, [R, BG, BG, BG, BG, BG]);
    child.wl.attach(None, 0, 0);
    child.wl.commit();
    p.quiet();
    root.wl.commit();
    p.image(&root, [BG; 6]);

    p.paint(&child.wl, 1, &[G]);
    root.wl.commit();
    p.image(&root, [G, BG, BG, BG, BG, BG]);
    p.paint(&child.wl, 1, &[B]);
    p.quiet();
    role.destroy();
    p.image(&root, [BG; 6]);
    child.wl.destroy();
    assert!(matches!(p.sync()[..], [Event::Destroyed(k)] if k == child.key));
    root.wl.commit();
    p.quiet();
}

#[test]
fn invalid_parent_and_stacking_references_are_protocol_errors() {
    let p = Pair::open(true, false);
    let wl = p.surface();
    p.role(&wl, &wl);
    p.rejected("wl_subcompositor", SubError::BadParent);

    let mut p = Pair::open(true, false);
    let a = p.surface();
    let b = p.surface();
    p.role(&b, &a);
    // Only the reverse edge should fail, not the initial role-free parent.
    assert!(matches!(
        p.sync()[..],
        [Event::Created(_), Event::Created(_)]
    ));
    p.role(&a, &b);
    p.rejected("wl_subcompositor", SubError::BadParent);

    let mut p = Pair::open(true, false);
    let root = p.top();
    let (child, role) = p.child(&root);
    role.place_above(&child.wl);
    p.rejected("wl_subsurface", StackError::BadSurface);

    let mut p = Pair::open(true, false);
    let root = p.top();
    let (_, role) = p.child(&root);
    role.place_below(&p.surface());
    p.rejected("wl_subsurface", StackError::BadSurface);
}

#[test]
fn duplicate_subsurface_and_conflicting_xdg_roles_are_protocol_errors() {
    let mut p = Pair::open(true, false);
    let root = p.top();
    let (child, _) = p.child(&root);
    p.role(&child.wl, &root.wl);
    p.rejected("wl_subcompositor", SubError::BadSurface);

    let mut p = Pair::open(true, false);
    let root = p.top();
    let other = p.top();
    p.role(&other.wl, &root.wl);
    p.rejected("wl_subcompositor", SubError::BadSurface);

    let mut p = Pair::open(true, false);
    let root = p.top();
    let (child, _) = p.child(&root);
    p.xdg(&child.wl);
    p.rejected("xdg_wm_base", WmError::Role);
}
