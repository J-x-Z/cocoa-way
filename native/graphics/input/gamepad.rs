// One blocking CWP1 connection, one virtual controller at a time.
const KEYS: [(u32, u16); 10] = [
    (0x1000, 0x130), (0x2000, 0x131), (0x4000, 0x133), (0x8000, 0x134), // A B X Y
    (0x0100, 0x136), (0x0200, 0x137), (0x0020, 0x13a), (0x0010, 0x13b), // LB RB Back Start
    (0x0040, 0x13d), (0x0080, 0x13e), // stick clicks
];
const AXES: [(u16, i32, i32); 8] = [
    (0, -32767, 32767), (1, -32767, 32767), (2, 0, 255), // X Y LT
    (3, -32767, 32767), (4, -32767, 32767), (5, 0, 255), // RX RY RT
    (16, -1, 1), (17, -1, 1), // HAT0X HAT0Y
];
type State = [i32; KEYS.len() + AXES.len()];
const NEUTRAL: State = [0; KEYS.len() + AXES.len()];

fn state(w: [u32; 8]) -> State {
    let bit = |mask| i32::from(w[1] & mask != 0);
    let mut s = NEUTRAL;
    for (v, (mask, _)) in s.iter_mut().zip(KEYS) {
        *v = bit(mask);
    }
    s[KEYS.len()..].copy_from_slice(&[
        w[4] as i32, -(w[5] as i32), w[2] as i32,
        w[6] as i32, -(w[7] as i32), w[3] as i32,
        bit(8) - bit(4), bit(2) - bit(1),
    ]);
    s
}

// input_event on Linux arm64: kernel timestamp (zero on injection), type, code, value.
const EVENT: usize = 24;
type Batch = [u8; EVENT * (NEUTRAL.len() + 1)];
fn report<'a>(old: Option<&State>, new: &State, out: &'a mut Batch) -> &'a [u8] {
    let mut n = 0;
    for (i, &value) in new.iter().enumerate() {
        if old.is_some_and(|s| s[i] == value) {
            continue;
        }
        let (kind, code) = if i < KEYS.len() {
            (1u16, KEYS[i].1)
        } else {
            (3u16, AXES[i - KEYS.len()].0)
        };
        out[n + 16..n + 18].copy_from_slice(&kind.to_le_bytes());
        out[n + 18..n + 20].copy_from_slice(&code.to_le_bytes());
        out[n + 20..n + EVENT].copy_from_slice(&value.to_le_bytes());
        n += EVENT;
    }
    if n != 0 {
        out[n..n + EVENT].fill(0); // EV_SYN / SYN_REPORT
        n += EVENT;
    }
    &out[..n]
}

#[cfg(not(test))]
fn main() -> std::process::ExitCode {
    if linux::run().is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

#[cfg(not(test))]
mod linux {
    use super::*;
    use std::ffi::CStr;
    use std::fs::{self, File, OpenOptions, Permissions};
    use std::io::{self, ErrorKind, Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
    use std::path::Path;
    use std::time::Duration;

    unsafe extern "C" {
        fn cw_pad_decode_v1(src: *const u8, len: u32, expected: u32, words: *mut u32) -> u32;
        fn ioctl(fd: i32, request: i32, ...) -> i32;
        fn fchown(fd: i32, owner: u32, group: u32) -> i32;
    }

    // Linux aarch64 UAPI (O_NOFOLLOW | O_NONBLOCK | O_NOCTTY).
    const FLAGS: i32 = 0x8000 | 0x800 | 0x100;
    const GROUP: u32 = 65534;
    const UI_GET_SYSNAME_64: u32 = 0x8040552c;
    const UI_DEV_CREATE: u32 = 0x5501;
    const UI_DEV_DESTROY: u32 = 0x5502;
    const UI_DEV_SETUP: u32 = 0x405c5503;
    const UI_ABS_SETUP: u32 = 0x401c5504;
    const UI_SET_EVBIT: u32 = 0x40045564;
    const UI_SET_KEYBIT: u32 = 0x40045565;
    const UI_SET_ABSBIT: u32 = 0x40045567;

    fn check(ok: bool) -> io::Result<()> {
        if ok { Ok(()) } else { Err(ErrorKind::InvalidData.into()) }
    }

    fn ctl(f: &File, request: u32, arg: usize) -> io::Result<()> {
        if unsafe { ioctl(f.as_raw_fd(), request as i32, arg) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn number(name: &str, prefix: &str) -> io::Result<u32> {
        let n = name.strip_prefix(prefix).and_then(|s| s.parse::<u32>().ok())
            .ok_or(ErrorKind::InvalidData)?;
        check(name == format!("{prefix}{n}"))?;
        Ok(n)
    }

    // Only inspect the inputN assigned by this open uinput description.
    fn event_node(input: &Path) -> io::Result<(String, u32)> {
        check(input.canonicalize()? == input)?;
        let mut found = None;
        for (i, item) in fs::read_dir(input)?.enumerate() {
            check(i < 64)?;
            let item = item?;
            let name = item.file_name().into_string().map_err(|_| ErrorKind::InvalidData)?;
            if !name.starts_with("event") {
                continue;
            }
            number(&name, "event")?;
            check(found.is_none() && item.file_type()?.is_dir())?;
            let mut dev = String::new();
            OpenOptions::new().read(true).custom_flags(FLAGS).open(item.path().join("dev"))?
                .take(32).read_to_string(&mut dev)?;
            let minor = number(dev.strip_suffix('\n').ok_or(ErrorKind::InvalidData)?, "13:")?;
            check(minor < 1 << 20)?;
            found = Some((name, minor));
        }
        found.ok_or(ErrorKind::NotFound.into())
    }

    fn authorize(f: &File) -> io::Result<()> {
        let mut buf = [0u8; 64];
        ctl(f, UI_GET_SYSNAME_64, buf.as_mut_ptr() as usize)?;
        let id = CStr::from_bytes_until_nul(&buf).ok().and_then(|s| s.to_str().ok())
            .ok_or(ErrorKind::InvalidData)?;
        number(id, "input")?;
        let input = Path::new("/sys/devices/virtual/input").join(id);
        let udev = Path::new("/run/udev/control").try_exists()?;
        // devtmpfs and udev may still be initializing. Retry only here, never at idle.
        for ms in [0, 10, 20, 40, 80, 160, 320, 640] {
            std::thread::sleep(Duration::from_millis(ms));
            let (name, minor) = match event_node(&input) {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                other => other?,
            };
            let path = Path::new("/dev/input").join(name);
            let meta = match path.symlink_metadata() {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                other => other?,
            };
            let dev = (13 << 8) | u64::from(minor & 255) | (u64::from(minor & !255) << 12);
            check(path.canonicalize()? == path && meta.file_type().is_char_device()
                && meta.rdev() == dev && meta.uid() == 0 && meta.nlink() == 1)?;
            if udev {
                let db = format!("/run/udev/data/c13:{minor}");
                match fs::symlink_metadata(db) {
                    Err(e) if e.kind() == ErrorKind::NotFound => continue,
                    Ok(m) if m.is_file() && m.uid() == 0 => {
                        // Replug can reuse a minor before the previous record is removed.
                        if m.modified()? < meta.modified()? {
                            continue;
                        }
                    }
                    _ => return Err(ErrorKind::InvalidData.into()),
                }
            }
            let node = OpenOptions::new().read(true).custom_flags(FLAGS).open(&path)?;
            let same = |m: &fs::Metadata| m.dev() == meta.dev() && m.ino() == meta.ino()
                && m.rdev() == dev && m.file_type().is_char_device() && m.nlink() == 1 && m.uid() == 0;
            check(same(&node.metadata()?))?;
            node.set_permissions(Permissions::from_mode(0o600))?;
            if unsafe { fchown(node.as_raw_fd(), 0, GROUP) } < 0 {
                return Err(io::Error::last_os_error());
            }
            // Winebus opens an evdev joystick with O_RDWR, even without
            // force feedback. This fd identifies only our own inputN.
            node.set_permissions(Permissions::from_mode(0o660))?;
            let after = node.metadata()?;
            check(same(&after) && same(&path.symlink_metadata()?) && after.gid() == GROUP
                && after.mode() & 0o7777 == 0o660)?;
            return Ok(());
        }
        Err(ErrorKind::TimedOut.into())
    }

    #[repr(C)]
    struct Setup {
        id: [u16; 4],
        name: [u8; 80],
        ff_max: u32,
    }

    struct Pad {
        file: File,
        last: State,
    }

    impl Pad {
        fn create() -> io::Result<Self> {
            let file = OpenOptions::new().write(true).custom_flags(FLAGS).open("/dev/uinput")?;
            let m = file.metadata()?;
            check(m.file_type().is_char_device() && m.rdev() == (10 << 8 | 223)
                && m.uid() == 0 && m.mode() & 6 == 0 && (m.gid() != GROUP || m.mode() & 0o060 == 0))?;
            ctl(&file, UI_SET_EVBIT, 1)?;
            ctl(&file, UI_SET_EVBIT, 3)?;
            for (_, code) in KEYS {
                ctl(&file, UI_SET_KEYBIT, code as usize)?;
            }
            // Keep the xpad Guide slot before the stick clicks; CWP1 can't press it.
            ctl(&file, UI_SET_KEYBIT, 0x13c)?;
            for (axis, min, max) in AXES {
                ctl(&file, UI_SET_ABSBIT, axis as usize)?;
                // u16 code, zero u16 padding, then input_absinfo (little-endian).
                let info = [i32::from(axis), 0, min, max, 0, 0, 0];
                ctl(&file, UI_ABS_SETUP, info.as_ptr() as usize)?;
            }
            // Proton winebus routes the virtual controller profile directly
            // through evdev. Ordinary USB pads would require an SDL backend.
            let mut setup = Setup { id: [3, 0x28de, 0x11ff, 1], name: [0; 80], ff_max: 0 };
            let name = b"Cocoa-Way Virtual Gamepad";
            setup.name[..name.len()].copy_from_slice(name);
            ctl(&file, UI_DEV_SETUP, &raw const setup as usize)?;
            ctl(&file, UI_DEV_CREATE, 0)?;
            let pad = Self { file, last: NEUTRAL };
            authorize(&pad.file)?;
            Ok(pad)
        }

        fn send(&mut self, next: State, force: bool) -> io::Result<()> {
            let mut out = [0; size_of::<Batch>()];
            self.file.write_all(report((!force).then_some(&self.last), &next, &mut out))?;
            self.last = next;
            Ok(())
        }
    }

    impl Drop for Pad {
        fn drop(&mut self) {
            // Even a failed partial write may have changed keys not in last.
            let _ = self.send(NEUTRAL, true);
            let _ = ctl(&self.file, UI_DEV_DESTROY, 0);
        }
    }

    pub fn run() -> io::Result<()> {
        // The supervisor passes an exclusive connected port; never read ahead or reopen.
        let mut input = unsafe { File::from_raw_fd(0) };
        let mut pad = None;
        let mut packet = [0; 24];
        for expected in 1..=u32::MAX {
            let n = loop {
                match input.read(&mut packet) {
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    other => break other?,
                }
            };
            if n == 0 {
                break;
            }
            input.read_exact(&mut packet[n..])?;
            let mut words = [0; 8];
            check(unsafe {
                cw_pad_decode_v1(packet.as_ptr(), 24, expected, words.as_mut_ptr())
            } == 1)?;
            match words[0] {
                0 => pad = None,
                1 => {
                    let device = match &mut pad {
                        Some(device) => device,
                        None => pad.insert(Pad::create()?),
                    };
                    device.send(state(words), false)?;
                }
                _ => return Err(ErrorKind::InvalidData.into()),
            }
        }
        Ok(())
    }
}

#[test]
fn xpad_changes_and_release() {
    let s = state([1, 0x5089, 254, 1, -32767i32 as u32, 32767, 18, -9i32 as u32]);
    let mut out = [0; size_of::<Batch>()];
    let events = report(Some(&NEUTRAL), &s, &mut out);
    let decode = |e: &[u8]| (
        u16::from_le_bytes(e[16..18].try_into().unwrap()),
        u16::from_le_bytes(e[18..20].try_into().unwrap()),
        i32::from_le_bytes(e[20..24].try_into().unwrap()),
    );
    assert_eq!(events.chunks_exact(EVENT).map(decode).collect::<Vec<_>>(), [
        (1, 0x130, 1), (1, 0x133, 1), (1, 0x13e, 1),
        (3, 0, -32767), (3, 1, -32767), (3, 2, 254), (3, 3, 18),
        (3, 4, 9), (3, 5, 1), (3, 16, 1), (3, 17, -1), (0, 0, 0),
    ]);
    assert!(report(Some(&s), &s, &mut out).is_empty());
    let opposite = state([1, 0x5086, 254, 1, -32767i32 as u32, 32767, 18, -9i32 as u32]);
    let delta = report(Some(&s), &opposite, &mut out);
    assert_eq!(delta.chunks_exact(EVENT).map(decode).collect::<Vec<_>>(), [
        (3, 16, -1), (3, 17, 1), (0, 0, 0),
    ]);
    let release = report(None, &NEUTRAL, &mut out);
    assert_eq!(release.len(), size_of::<Batch>());
    assert!(release.chunks_exact(EVENT).map(decode).all(|e| e.2 == 0));
    assert_eq!(decode(release.last_chunk::<EVENT>().unwrap()), (0, 0, 0));
}
