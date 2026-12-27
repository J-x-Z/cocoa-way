//! wp_viewporter and fractional scale v1 for the retained SHM tree. Protocol
//! values are 24.8 fixed point; keep exact edges until sampling a pixel center.
use crate::{Provider, State, Transform};
use cocoa_way_core::Size;
use std::io;
use wayland_backend::server::ObjectId;
use wayland_protocols::wp::{
    fractional_scale::v1::server::{
        wp_fractional_scale_manager_v1::{self as manager, WpFractionalScaleManagerV1},
        wp_fractional_scale_v1::WpFractionalScaleV1,
    },
    viewporter::server::{
        wp_viewport::{self, Error, WpViewport},
        wp_viewporter::{self, WpViewporter},
    },
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

impl Provider {
    /// Enable these globals before dispatch. Retained pixels are necessary:
    /// a client may recrop a buffer long after wl_buffer.release.
    pub fn enable_viewports(&mut self, preferred_120: u32) -> io::Result<()> {
        if self.dispatched
            || self.state.tree.is_none()
            || self.state.preferred_120.is_some()
            || !(120..=1920).contains(&preferred_120)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let h = self.display.handle();
        h.create_global::<State, WpViewporter, _>(1, ());
        h.create_global::<State, WpFractionalScaleManagerV1, _>(1, ());
        self.state.preferred_120 = Some(preferred_120);
        Ok(())
    }
}

/// Logical presentation of an already cropped frame. Raw client source
/// rectangles never leave the guest.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Viewport {
    pub logical: Size,
    pub scale_120: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct View {
    /// Post-transform pixels in units of 1/256 px, not surface-local units.
    pub source: [u32; 4],
    pub logical: Size,
}

#[derive(Default)]
pub(crate) struct Settings {
    viewport: Option<WpViewport>,
    source: Option<[u32; 4]>,
    destination: Option<Size>,
    fractional: bool,
}

impl Settings {
    pub fn resolve(
        &self,
        pixels: Option<Size>,
        scale: u32,
        transform: Transform,
    ) -> Result<Option<View>, ()> {
        let Some(vp) = &self.viewport else {
            return Ok(None);
        };
        if self.destination.is_none()
            && self
                .source
                .is_some_and(|[_, _, w, h]| w % 256 != 0 || h % 256 != 0)
        {
            vp.post_error(
                Error::BadSize,
                "fractional source size requires a destination",
            );
            return Err(());
        }
        let Some(mut size) = pixels else {
            return Ok(None);
        };
        if !transform.quarter_turns.is_multiple_of(2) {
            std::mem::swap(&mut size.w, &mut size.h);
        }
        let whole = [0, 0, size.w * 256, size.h * 256];
        let source = if let Some(src) = self.source {
            let [x, y, w, h] = src.map(|v| u64::from(v) * u64::from(scale));
            if x + w > u64::from(whole[2]) || y + h > u64::from(whole[3]) {
                vp.post_error(Error::OutOfBuffer, "source outside transformed buffer");
                return Err(());
            }
            [x, y, w, h].map(|v| v as u32)
        } else {
            whole
        };
        let logical = self.destination.unwrap_or_else(|| Size {
            w: source[2] / 256 / scale,
            h: source[3] / 256 / scale,
        });
        if !logical.valid() {
            vp.post_error(Error::BadSize, "unsupported viewport extent");
            return Err(());
        }
        if source == whole && logical.w * scale == size.w && logical.h * scale == size.h {
            return Ok(None);
        }
        Ok(Some(View { source, logical }))
    }
}

impl GlobalDispatch<WpViewporter, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WpViewporter>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<WpViewporter, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        obj: &WpViewporter,
        request: wp_viewporter::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let wp_viewporter::Request::GetViewport { id, surface } = request else {
            return;
        };
        let pending = &mut state.surfaces.get_mut(&surface.id()).unwrap().settings;
        if pending.viewport.is_some() {
            return obj.post_error(
                wp_viewporter::Error::ViewportExists,
                "surface already has a viewport",
            );
        }
        pending.viewport = Some(init.init(id, surface.id()));
    }
}

impl Dispatch<WpViewport, ObjectId> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        obj: &WpViewport,
        request: wp_viewport::Request,
        id: &ObjectId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use wp_viewport::Request;
        let Some(surface) = state.surfaces.get_mut(id) else {
            if !matches!(request, Request::Destroy) {
                obj.post_error(Error::NoSurface, "surface destroyed");
            }
            return;
        };
        let settings = &mut surface.settings;
        match request {
            Request::SetSource {
                x,
                y,
                width,
                height,
            } => {
                let src = [x, y, width, height];
                if src == [-1.0; 4] {
                    settings.source = None;
                } else if x < 0. || y < 0. || width <= 0. || height <= 0. {
                    obj.post_error(Error::BadValue, "invalid viewport source");
                } else {
                    settings.source = Some(src.map(|v| (v * 256.) as u32));
                }
            }
            Request::SetDestination { width, height } => {
                if (width, height) == (-1, -1) {
                    settings.destination = None;
                } else if width <= 0 || height <= 0 {
                    obj.post_error(Error::BadValue, "invalid viewport destination");
                } else {
                    settings.destination = Some(Size {
                        w: width as u32,
                        h: height as u32,
                    });
                }
            }
            Request::Destroy => {
                settings.viewport = None;
                settings.source = None;
                settings.destination = None;
            }
            _ => {}
        }
    }
}

impl GlobalDispatch<WpFractionalScaleManagerV1, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WpFractionalScaleManagerV1>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(new, ());
    }
}

impl Dispatch<WpFractionalScaleManagerV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        obj: &WpFractionalScaleManagerV1,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let manager::Request::GetFractionalScale { id, surface } = request else {
            return;
        };
        let pending = &mut state.surfaces.get_mut(&surface.id()).unwrap().settings;
        if pending.fractional {
            return obj.post_error(
                manager::Error::FractionalScaleExists,
                "fractional scale already exists",
            );
        }
        pending.fractional = true;
        let resource = init.init(id, surface.id());
        resource.preferred_scale(state.preferred_120.expect("enabled before dispatch"));
    }
}

impl Dispatch<WpFractionalScaleV1, ObjectId> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WpFractionalScaleV1,
        _: <WpFractionalScaleV1 as Resource>::Request,
        id: &ObjectId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        // Destroy is the only request. The surface can die first.
        if let Some(surface) = state.surfaces.get_mut(id) {
            surface.settings.fractional = false;
        }
    }
}
