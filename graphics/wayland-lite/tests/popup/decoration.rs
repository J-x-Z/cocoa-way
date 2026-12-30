use super::client::{Pair, Wire};
use wayland_protocols::xdg::{
    decoration::zv1::client::zxdg_toplevel_decoration_v1::{Error, Mode, ZxdgToplevelDecorationV1},
    shell::client::xdg_toplevel::XdgToplevel,
};

const FRAME: &str = "zxdg_toplevel_decoration_v1";

fn viewer() -> Pair {
    Pair::setup(true, |p| {
        p.enable_server_decorations().unwrap();
        assert!(p.enable_server_decorations().is_err());
    })
}

fn decorate(p: &Pair, top: &XdgToplevel) -> ZxdgToplevelDecorationV1 {
    p.decorations()
        .unwrap()
        .get_toplevel_decoration(top, &p.q, ())
}

fn configured(p: &mut Pair) -> u32 {
    let events = p.sync();
    let [
        Wire::Top(_, _, _, _),
        Wire::Decoration(Mode::ServerSide),
        Wire::Configure(serial),
    ] = events[..]
    else {
        panic!("wrong configure order: {events:?}");
    };
    serial
}

#[test]
fn disabled_by_default_and_no_implicit_decoration() {
    let mut p = Pair::new(true);
    assert!(p.decorations().is_none());
    assert!(p.provider.enable_server_decorations().is_err());
    viewer().top();
}

#[test]
fn mode_is_paired_with_shell_configure_across_ack_and_remap() {
    let mut p = viewer();
    let w = p.window();
    let top = w.xdg.get_toplevel(&p.q, ());
    let frame = decorate(&p, &top);
    p.decorations().unwrap().destroy();
    frame.set_mode(Mode::ServerSide);
    assert!(p.sync().is_empty());
    w.wl.commit();
    let first = configured(&mut p);
    frame.set_mode(Mode::ClientSide);
    let second = configured(&mut p);
    assert_ne!(first, second);
    w.xdg.ack_configure(second);
    p.attach(&w);
    assert!(p.sync().is_empty());
    frame.unset_mode();
    w.xdg.ack_configure(configured(&mut p));
    w.wl.attach(None, 0, 0);
    w.wl.commit();
    assert!(p.sync().is_empty());
    w.wl.commit();
    w.xdg.ack_configure(configured(&mut p));
    p.attach(&w);
    frame.destroy();
    top.destroy();
    w.xdg.destroy();
    w.wl.destroy();
    assert!(p.sync().is_empty());
}

#[test]
fn older_bare_configure_cannot_authorize_a_decorated_buffer() {
    let mut p = viewer();
    let w = p.window();
    let top = w.xdg.get_toplevel(&p.q, ());
    w.wl.commit();
    let [_, Wire::Configure(first)] = p.sync()[..] else {
        panic!()
    };
    let _frame = decorate(&p, &top);
    assert_ne!(first, configured(&mut p));
    w.xdg.ack_configure(first);
    p.attach(&w);
    p.rejected(FRAME, Error::UnconfiguredBuffer);
}

#[test]
fn rejects_a_mapped_toplevel() {
    let mut p = viewer();
    let (_, top, _) = p.top();
    decorate(&p, &top);
    p.rejected(FRAME, Error::UnconfiguredBuffer);
}

#[test]
fn unique_decoration_must_be_destroyed_first() {
    for duplicate in [false, true] {
        let p = viewer();
        let w = p.window();
        let top = w.xdg.get_toplevel(&p.q, ());
        let _frame = decorate(&p, &top);
        if duplicate {
            decorate(&p, &top);
            p.rejected(FRAME, Error::AlreadyConstructed);
        } else {
            top.destroy();
            p.rejected(FRAME, Error::Orphaned);
        }
    }
}
