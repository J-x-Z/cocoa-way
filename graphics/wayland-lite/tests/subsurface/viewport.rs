use super::{
    B, BG, Event, G, Pair, R,
    client::{Pointer::*, argb},
};
use cocoa_way_core::{
    Size,
    input::{Event as Input, Sample},
};
use cocoa_wayland_lite::{Frame, Viewport};
use wayland_client::protocol::wl_output::Transform;
use wayland_protocols::wp::{
    fractional_scale::v1::client::wp_fractional_scale_manager_v1::Error as ScaleError,
    viewporter::client::{wp_viewport::Error, wp_viewporter::Error as ManagerError},
};

fn image(p: &mut Pair) -> Frame {
    let mut events = p.sync();
    assert_eq!(events.len(), 1, "{events:?}");
    let Event::Attached(f) = events.pop().unwrap() else {
        panic!("not a frame")
    };
    f
}

#[test]
fn crop_and_destination_apply_on_commit_without_reattaching_released_storage() {
    use std::os::unix::fs::FileExt;
    let mut p = Pair::scaled();
    let root = p.top();
    let fractional = p.fractional(&root.wl);
    assert_eq!(p.preferred(), [180]);
    fractional.destroy();
    p.fractional(&root.wl);
    assert_eq!(p.preferred(), [180]);
    let view = p.viewport(&root.wl);
    let source = [R, G, B, B, G, R];
    let (buffer, file) = p.paint(&root.wl, 3, &source);
    p.image(&root, source);
    assert_eq!(p.releases(buffer), 1);
    file.write_all_at(&[0; 24], 0).unwrap();
    view.set_source(0.75, 0., 1.5, 2.);
    view.set_destination(4, 3);
    p.quiet();
    root.wl.commit();
    let cropped = image(&mut p);
    assert_eq!((cropped.width, cropped.height), (2, 2));
    assert_eq!(cropped.pixels, argb(&[G; 4]));
    assert_eq!(
        cropped.viewport,
        Some(Viewport {
            logical: Size { w: 4, h: 3 },
            scale_120: 180
        })
    );
    view.set_source(-1., -1., -1., -1.);
    view.set_destination(2, 1);
    root.wl.commit();
    let scaled = image(&mut p);
    assert_eq!(scaled.pixels, argb(&source));
    assert_eq!(
        scaled.viewport,
        Some(Viewport {
            logical: Size { w: 2, h: 1 },
            scale_120: 180
        })
    );
    view.destroy();
    p.quiet();
    root.wl.commit();
    p.image(&root, source);
    assert_eq!(p.releases(buffer), 1);
}

#[test]
fn synchronized_child_scales_paint_and_hit_test_together() {
    let mut p = Pair::scaled();
    let root = p.top();
    let (child, role) = p.child(&root);
    role.set_position(1, 0);
    let view = p.viewport(&child.wl);
    view.set_destination(1, 1);
    p.paint(&child.wl, 3, &[R, G, B]);
    root.wl.commit();
    p.image(&root, [BG, G, BG, BG, BG, BG]);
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
    let id = root.key.id as u32;
    let sub = child.key.id as u32;
    assert_eq!(send(&mut p, 1, Input::Focus(true)), [Enter(id, 0, 0)]);
    view.set_destination(2, 2);
    child.wl.commit();
    p.quiet();
    assert_eq!(
        send(&mut p, 2, Input::Absolute { x: 2, y: 1 }),
        [Motion(2, 1)]
    );
    root.wl.commit();
    p.image(&root, [BG, R, B, BG, R, B]);
    assert_eq!(p.pointer(), [Leave(id), Enter(sub, 1, 1)]);
    view.set_destination(-1, -1);
    child.wl.commit();
    root.wl.commit();
    p.image(&root, [BG, R, G, BG, BG, BG]);
    assert_eq!(p.pointer(), [Leave(sub), Enter(id, 2, 1)]);
}

#[test]
fn single_pixel_backdrop_does_not_downsample_child_tree() {
    let mut p = Pair::scaled();
    let root = p.top();
    let viewport = p.viewport(&root.wl);
    viewport.set_destination(4, 2);
    let (child, role) = p.child(&root);
    role.set_position(1, 0);
    p.viewport(&child.wl).set_destination(2, 2);
    p.paint(&child.wl, 3, &[R, G, B, R, G, B, R, G, B]);
    p.paint(&root.wl, 1, &[BG]);
    let f = image(&mut p);
    assert_eq!((f.width, f.height), (6, 3));
    assert_eq!(
        f.viewport,
        Some(Viewport {
            logical: Size { w: 4, h: 2 },
            scale_120: 180
        })
    );
    assert_eq!(f.pixels, argb(&[BG, R, G, B, BG, BG].repeat(3)));
}

#[test]
fn source_is_after_buffer_rotation_and_scale() {
    let mut p = Pair::scaled();
    let root = p.top();
    root.wl.set_buffer_transform(Transform::_90);
    root.wl.set_buffer_scale(2);
    let view = p.viewport(&root.wl);
    view.set_source(0., 1., 1., 1.);
    p.paint(&root.wl, 4, &[R, R, G, B, B, B, R, G]);
    let f = image(&mut p);
    assert_eq!((f.width, f.height, f.scale), (2, 2, 2));
    assert_eq!(f.pixels, argb(&[R, G, G, B]));
    assert_eq!(
        f.viewport,
        Some(Viewport {
            logical: Size { w: 1, h: 1 },
            scale_120: 240
        })
    );
    view.set_source(0., 0., 1. + 1. / 256., 1.);
    view.set_destination(1, 1);
    root.wl.commit();
    p.rejected("wp_viewport", Error::OutOfBuffer);
}

#[test]
fn null_buffer_defers_source_bounds_until_next_attach() {
    let mut p = Pair::scaled();
    let root = p.top();
    let (child, _role) = p.child(&root);
    let v = p.viewport(&child.wl);
    v.set_source(0., 0., 4., 1.);
    child.wl.attach(None, 0, 0);
    child.wl.commit();
    p.quiet();
    p.paint(&child.wl, 3, &[R, G, B]);
    p.rejected("wp_viewport", Error::OutOfBuffer);
}

#[test]
fn bad_state_posts_the_right_extension_errors() {
    for case in 0..6 {
        let mut p = Pair::scaled();
        let root = p.top();
        let vp = p.viewport(&root.wl);
        match case {
            0 => {
                p.viewport(&root.wl);
                p.rejected("wp_viewporter", ManagerError::ViewportExists);
            }
            1 => {
                p.fractional(&root.wl);
                p.fractional(&root.wl);
                p.rejected(
                    "wp_fractional_scale_manager_v1",
                    ScaleError::FractionalScaleExists,
                );
            }
            2 => {
                vp.set_destination(3, -1);
                p.rejected("wp_viewport", Error::BadValue);
            }
            3 => {
                vp.set_source(0., 0., -1., -1.);
                p.rejected("wp_viewport", Error::BadValue);
            }
            4 => {
                vp.set_source(0., 0., 1.5, 1.);
                p.quiet();
                root.wl.commit();
                p.rejected("wp_viewport", Error::BadSize);
            }
            _ => {
                let orphan = p.surface();
                let obj = p.viewport(&orphan);
                orphan.destroy();
                obj.set_destination(1, 1);
                p.rejected("wp_viewport", Error::NoSurface);
            }
        }
    }
}
