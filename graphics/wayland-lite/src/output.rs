//! A single, fixed virtual output for one client connection.
use std::{cell::RefCell, io, rc::Rc};

use wayland_backend::server::ClientId;
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::{
        wl_output::{Mode, Subpixel, Transform, WlOutput},
        wl_surface::WlSurface,
    },
};

use crate::{Provider, State};

const MAX_BINDINGS: usize = 32;

pub use cocoa_way_core::transport::OutputMode as OutputConfig;

impl Provider {
    /// Advertise one wl_output v4, once before the first dispatch, on any provider.
    /// Mapped surfaces cover this virtual output. Clients choose their own buffer
    /// scale; the advertised refresh rate does not schedule callbacks or presentation.
    /// Up to 32 simultaneous bindings are allowed (v1/v2 have no release request).
    pub fn enable_output(&mut self, config: OutputConfig) -> io::Result<()> {
        if self.peer.0.get().is_some() {
            return Err(io::ErrorKind::NotConnected.into());
        }
        if self.dispatched || self.state.output.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "enable output once before dispatch",
            ));
        }
        if [
            config.width,
            config.height,
            config.scale,
            config.refresh_millihz,
        ]
        .iter()
        .any(|&v| v == 0 || v > i32::MAX as u32)
            || config.scale > config.width.min(config.height)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid output mode or scale",
            ));
        }
        self.display
            .handle()
            .create_global::<State, WlOutput, _>(4, config);
        self.state.output = Some(Output::default());
        Ok(())
    }
}

// All mapped surfaces share the same bounded set, including when xdg role
// destruction unmaps a surface outside wl_surface.commit.
#[derive(Clone, Default)]
pub(crate) struct Output(Rc<RefCell<Vec<WlOutput>>>);

pub(crate) struct Membership {
    surface: WlSurface,
    output: Output,
}

impl Output {
    pub fn track(&self, surface: WlSurface) -> Membership {
        Membership {
            surface,
            output: self.clone(),
        }
    }
}

impl Membership {
    pub fn enter(&self) {
        for output in self.output.0.borrow().iter() {
            self.surface.enter(output);
        }
    }

    pub fn leave(&self) {
        for output in self.output.0.borrow().iter() {
            self.surface.leave(output);
        }
    }
}

impl GlobalDispatch<WlOutput, OutputConfig> for State {
    fn bind(
        state: &mut Self,
        dh: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        config: &OutputConfig,
        init: &mut DataInit<'_, Self>,
    ) {
        let resource = init.init(new, ());
        let output = state.output.as_ref().unwrap();
        if output.0.borrow().len() >= MAX_BINDINGS {
            return state.limit(dh, c"output binding limit");
        }
        resource.geometry(
            0,
            0,
            0,
            0,
            Subpixel::Unknown,
            "Cocoa-Way".into(),
            "Virtual".into(),
            Transform::Normal,
        );
        resource.mode(
            Mode::Current | Mode::Preferred,
            config.width as i32,
            config.height as i32,
            config.refresh_millihz as i32,
        );
        if resource.version() >= 2 {
            resource.scale(config.scale as i32);
            if resource.version() >= 4 {
                resource.name("CW-1".into());
                resource.description("Cocoa-Way virtual output".into());
            }
            resource.done();
        }
        // A late or additional binding needs its own enter, after its metadata.
        for s in state.surfaces.values().filter(|s| match &state.tree {
            Some(tree) if !s.cursor_role => tree.visible(s.key),
            _ => s.mapped(),
        }) {
            if let Some(membership) = &s.output {
                membership.surface.enter(&resource);
            }
        }
        output.0.borrow_mut().push(resource);
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: <WlOutput as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // release is handled by destroyed; never refer to a released object in leave.
    }

    fn destroyed(state: &mut Self, _: ClientId, resource: &WlOutput, _: &()) {
        let output = state.output.as_ref().unwrap();
        output.0.borrow_mut().retain(|o| o != resource);
    }
}
