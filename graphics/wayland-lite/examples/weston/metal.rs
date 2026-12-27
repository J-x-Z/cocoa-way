//! Diagnostic only: serial readback verifies every output pixel. Never use
//! these synchronous checks for production pacing or visible latency.
use cocoa_way_core::{Damage, Format, raster::Image};
use cocoa_way_surface_metal::MetalReceiver;
use std::time::Instant;

struct Record {
    frame: u64,
    path: &'static str,
    uploaded: usize,
    submit_ns: u128,
    gpu_ns: Option<u64>,
    readback_ns: u128,
}

pub(super) struct Check {
    full: MetalReceiver,
    delta: MetalReceiver,
    records: Vec<Record>,
}

impl Check {
    pub fn new() -> Self {
        Self {
            full: MetalReceiver::new().unwrap(),
            delta: MetalReceiver::new().unwrap(),
            records: Vec::with_capacity(2 * super::FRAMES as usize),
        }
    }

    pub fn verify(&mut self, frame: u64, image: &Image, damage: &Damage) {
        let mut expected = image.bytes().to_vec();
        if image.desc.format == Format::Xrgb8888 {
            for pixel in expected.as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
        } else {
            assert_eq!(image.desc.format, Format::Argb8888);
        }
        let mut pair = [
            ("full", &mut self.full, &Damage::Full),
            ("delta", &mut self.delta, damage),
        ];
        if frame.is_multiple_of(2) {
            pair.reverse();
        }
        for (path, receiver, update) in pair {
            let before = Instant::now();
            let ticket = receiver.submit(image, update).unwrap();
            let submitted = Instant::now();
            let result = receiver.readback_blocking().unwrap();
            let readback_ns = submitted.elapsed().as_nanos();
            assert_eq!((ticket.serial, result.serial), (image.serial, image.serial));
            assert_eq!(
                (result.width, result.height),
                (image.desc.pixels.w, image.desc.pixels.h)
            );
            assert!(
                expected == result.bgra,
                "Metal pixel mismatch at {path} frame {frame}"
            );
            self.records.push(Record {
                frame,
                path,
                uploaded: ticket.uploaded_bytes,
                submit_ns: (submitted - before).as_nanos(),
                gpu_ns: result.gpu_ns,
                readback_ns,
            });
        }
    }

    pub fn report(&self) {
        for r in &self.records {
            println!(
                "CW_METAL {} {} {} {} {} {}",
                r.frame,
                r.path,
                r.uploaded,
                r.submit_ns,
                r.gpu_ns.unwrap_or(0),
                r.readback_ns
            );
        }
    }
}
