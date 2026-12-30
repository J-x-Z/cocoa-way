impl Pointers {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn motion(&self, micros: u64, delta: [i32; 2], unaccelerated: [i32; 2]) {
        // Opposing samples can cancel in InputQueue. Still consume the serial.
        if delta == [0; 2] && unaccelerated == [0; 2] {
            return;
        }
        let logical = |v| f64::from(v) / 256.0;
        let [x, y] = delta.map(logical);
        let [ux, uy] = unaccelerated.map(logical);
        for (_, device) in &self.0 {
            device.relative_motion((micros >> 32) as u32, micros as u32, x, y, ux, uy);
        }
        // SDL3 consumes relative deltas on wl_pointer.frame. Close each
        // subscribed parent once, after all of its children have received them.
        for (i, (pointer, _)) in self.0.iter().enumerate() {
            if !self.0[..i].iter().any(|(parent, _)| parent == pointer) {
                super::frame(pointer);
            }
        }
    }
}
