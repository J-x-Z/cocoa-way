use std::{
    collections::BTreeSet,
    ffi::CStr,
    fs::File,
    io,
    os::{fd::AsFd, unix::fs::FileExt},
};

use wayland_server::{
    Resource,
    protocol::{
        wl_keyboard::{KeyState, KeymapFormat, WlKeyboard},
        wl_surface::WlSurface,
    },
};

use super::{Focus, invalid, next};

pub(super) struct Keyboard {
    keymap: File,
    size: u32,
    rate: i32,
    delay: i32,
    pub devices: Vec<WlKeyboard>,
}

impl Keyboard {
    pub fn new(keymap: File, rate: i32, delay: i32) -> io::Result<Self> {
        if rate < 0 || delay < 0 {
            return Err(invalid("negative keyboard repeat rate or delay"));
        }
        let meta = keymap.metadata()?;
        if !meta.is_file() || !(1..=1024 * 1024).contains(&meta.len()) {
            return Err(invalid("expected a dedicated keymap file of at most 1 MiB"));
        }
        let size = meta.len() as u32;
        let mut bytes = vec![0; size as usize];
        keymap.read_exact_at(&mut bytes, 0)?;
        let text = CStr::from_bytes_with_nul(&bytes)
            .ok()
            .and_then(|s| s.to_str().ok())
            .ok_or_else(|| invalid("keymap requires UTF-8 with a single final NUL"))?;
        let words = text
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|word| !word.is_empty());
        if words.clone().next() != Some("xkb_keymap")
            || !text.trim_end().ends_with("};")
            || words
                .clone()
                .any(|word| word.eq_ignore_ascii_case("include"))
            || ![
                "xkb_keycodes",
                "xkb_types",
                "xkb_compatibility",
                "xkb_symbols",
            ]
            .iter()
            .all(|section| words.clone().any(|word| word == *section))
        {
            return Err(invalid("expected an expanded XKB text v1 keymap"));
        }
        Ok(Self {
            keymap,
            size,
            rate,
            delay,
            devices: Vec::new(),
        })
    }

    pub fn bind(&mut self, device: WlKeyboard, focus: Option<&Focus>) {
        device.keymap(KeymapFormat::XkbV1, self.keymap.as_fd(), self.size);
        if device.version() >= 4 {
            device.repeat_info(self.rate, self.delay);
        }
        if let Some(focus) = focus {
            focus.enter_keyboard(&device);
        }
        self.devices.push(device);
    }

    pub fn key(&self, seq: u32, time: u32, code: u16, edge: KeyState) {
        for device in &self.devices {
            device.key(seq, time, code.into(), edge);
        }
    }
}

#[derive(Default)]
pub(super) struct Keys {
    pressed: BTreeSet<u16>,
    masks: [u32; 4],
}

impl Focus {
    pub(super) fn enter_keyboard(&self, device: &WlKeyboard) {
        let keys = self
            .keys
            .pressed
            .iter()
            .flat_map(|&k| u32::from(k).to_ne_bytes())
            .collect();
        device.enter(self.enter_serial, &self.surface, keys);
        self.keys.modifiers(device, self.enter_serial);
    }
}

impl Keys {
    pub fn new(masks: [u32; 4]) -> Self {
        Self {
            masks,
            ..Self::default()
        }
    }

    fn modifiers(&self, device: &WlKeyboard, serial: u32) {
        let [depressed, latched, locked, group] = self.masks;
        device.modifiers(serial, depressed, latched, locked, group);
    }

    pub fn update(&mut self, keyboard: &Keyboard, masks: [u32; 4], serial: u32) {
        if masks != self.masks {
            self.masks = masks;
            for device in &keyboard.devices {
                self.modifiers(device, serial);
            }
        }
    }

    pub fn transition(
        &mut self,
        code: u16,
        down: bool,
        repeat: bool,
    ) -> io::Result<Option<KeyState>> {
        // KEY_RESERVED is not a key. KEY_MAX also bounds the enter array.
        if !(1..=0x2ff).contains(&code) {
            return Err(invalid("invalid evdev key code"));
        }
        match (down, repeat) {
            (true, false) if self.pressed.insert(code) => Ok(Some(KeyState::Pressed)),
            (false, false) if self.pressed.remove(&code) => Ok(Some(KeyState::Released)),
            (true, true) if self.pressed.contains(&code) => Ok(None),
            _ => Err(invalid("invalid key transition")),
        }
    }

    pub fn leave(mut self, keyboard: &Keyboard, serial: &mut u32, time: u32, surface: &WlSurface) {
        for &code in &self.pressed {
            keyboard.key(next(serial), time, code, KeyState::Released);
        }
        if self.masks != [0; 4] {
            self.update(keyboard, [0; 4], next(serial));
        }
        let seq = next(serial);
        for device in &keyboard.devices {
            device.leave(seq, surface);
        }
    }
}
