//! Discover the private lanes by exact sysfs name, never by port order.
use super::invalid;
use std::{
    ffi::{OsStr, OsString},
    io::{self, ErrorKind, Read},
};

type Ports<T> = ([T; 3], [Option<T>; 2]);
const NAMES: [&str; 5] = [
    "org.cocoaway.surface.control.v1",
    "org.cocoaway.surface.input.v1",
    "org.cocoaway.surface.graphics.v1",
    "org.cocoaway.surface.cursor.v1",
    "org.cocoaway.surface.clipboard.v1",
];
const MAX_ENTRIES: usize = 4096;

struct Device {
    node: String,
    dev: Vec<u8>,
}

impl Device {
    fn matches(&self, is_char: bool, rdev: u64) -> bool {
        // Linux packs the low eight minor bits below the 12-bit major.
        let major = (rdev >> 8) & 0xfff;
        let minor = (rdev & 0xff) | ((rdev >> 12) & 0xfff00);
        is_char && rdev <= u32::MAX as u64 && self.dev == format!("{major}:{minor}").as_bytes()
    }

    #[cfg(target_os = "linux")]
    fn verify(&self, meta: std::fs::Metadata) -> io::Result<()> {
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        if !self.matches(meta.file_type().is_char_device(), meta.rdev()) {
            return Err(invalid("VirtIO character device does not match sysfs"));
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn preflight(&self, lane: &str) -> io::Result<()> {
        use rustix::fs::{Access, access};
        let path = std::path::Path::new("/dev").join(&self.node);
        // Even opening then closing the first port can terminate a pending
        // application. Check all requested lanes before touching any of them.
        std::fs::symlink_metadata(&path)
            .and_then(|meta| self.verify(meta))
            .and_then(|_| access(&path, Access::READ_OK | Access::WRITE_OK).map_err(io::Error::from))
            .map_err(|err| {
                let hint = match err.kind() {
                    ErrorKind::PermissionDenied => "; your Linux user needs read/write access to this port; do not run the bridge as root",
                    ErrorKind::NotFound => "; sysfs lists this port but its device node is missing; check devtmpfs and udev in Linux",
                    _ => "",
                };
                io::Error::new(err.kind(), format!("{lane} ({}): {err}{hint}", path.display()))
            })
    }

    #[cfg(target_os = "linux")]
    fn open(self) -> io::Result<super::Port> {
        use rustix::fs::{Mode, OFlags, open};
        let path = std::path::Path::new("/dev").join(&self.node);
        self.verify(std::fs::symlink_metadata(&path)?)?;
        let flags =
            OFlags::RDWR | OFlags::NOFOLLOW | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let file = std::fs::File::from(open(&path, flags, Mode::empty())?);
        self.verify(file.metadata()?)?;
        super::Port::new(file)
    }
}

fn valid_node(node: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    node.strip_prefix("vport")
        .and_then(|pair| pair.split_once('p'))
        .is_some_and(|(bus, port)| digits(bus) && digits(port))
}

fn attribute(reader: impl Read) -> io::Result<Vec<u8>> {
    // Longer than any accepted name or dev value, even with the final LF.
    let mut bytes = Vec::new();
    reader.take(64).read_to_end(&mut bytes)?;
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    Ok(bytes)
}

fn discover<R: Read>(
    pointer: bool,
    text: bool,
    entries: impl Iterator<Item = io::Result<OsString>>,
    mut read: impl FnMut(&OsStr, &str) -> io::Result<R>,
) -> io::Result<Ports<Device>> {
    let mut ports = [None, None, None, None, None];
    let names = &NAMES[..if text {
        5
    } else if pointer {
        4
    } else {
        3
    }];
    for (index, entry) in entries.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(invalid("too many VirtIO port entries"));
        }
        let node = entry?;
        let attribute_error = |field: &str, error: io::Error| {
            let node = node
                .to_str()
                .filter(|n| valid_node(n))
                .unwrap_or("<invalid>");
            io::Error::new(
                error.kind(),
                format!("cannot read /sys/class/virtio-ports/{node}/{field}: {error}"),
            )
        };
        let name = match read(&node, "name") {
            Ok(file) => attribute(file),
            Err(e) if e.kind() == ErrorKind::NotFound => continue, // Unnamed console.
            Err(e) => Err(e),
        }
        .map_err(|err| attribute_error("name", err))?;
        let Some(slot) = names.iter().position(|n| n.as_bytes() == name) else {
            continue;
        };
        let node = node
            .to_str()
            .filter(|n| valid_node(n))
            .ok_or_else(|| invalid("invalid VirtIO port node"))?;
        let dev = read(OsStr::new(node), "dev")
            .and_then(attribute)
            .map_err(|err| attribute_error("dev", err))?;
        if ports[slot].is_some() || ports.iter().flatten().any(|p: &Device| p.dev == dev) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!(
                    "duplicate VirtIO port name or device: {} (/dev/{node})",
                    names[slot]
                ),
            ));
        }
        ports[slot] = Some(Device {
            node: node.to_owned(),
            dev,
        });
    }
    let missing = |i: usize| {
        let hint = if i == 4 {
            "; enable Manual Clipboard on the Mac for this boot"
        } else {
            ""
        };
        io::Error::new(ErrorKind::NotFound, format!("missing {}{hint}", NAMES[i]))
    };
    let [control, input, graphics, cursor, clipboard] = ports;
    Ok((
        [
            control.ok_or_else(|| missing(0))?,
            input.ok_or_else(|| missing(1))?,
            graphics.ok_or_else(|| missing(2))?,
        ],
        [
            if pointer {
                Some(cursor.ok_or_else(|| missing(3))?)
            } else {
                None
            },
            if text {
                Some(clipboard.ok_or_else(|| missing(4))?)
            } else {
                None
            },
        ],
    ))
}

fn class_error(err: io::Error) -> io::Error {
    let hint = if err.kind() == ErrorKind::NotFound {
        "; check that Linux has sysfs mounted and the VirtIO console driver (virtio_console) available"
    } else {
        ""
    };
    io::Error::new(
        err.kind(),
        format!("cannot inspect /sys/class/virtio-ports: {err}{hint}"),
    )
}

#[cfg(target_os = "linux")]
fn devices(pointer: bool, text: bool) -> io::Result<Ports<Device>> {
    use rustix::process::{getegid, geteuid, getgid, getuid};
    use std::{fs, path::Path};

    if getuid() != geteuid() || getgid() != getegid() {
        return Err(invalid("run-virtio refuses setuid or setgid credentials"));
    }
    let class = Path::new("/sys/class/virtio-ports");
    let entries = fs::read_dir(class)
        .map_err(class_error)?
        .map(|entry| entry.map(|e| e.file_name()));
    let ports = discover(pointer, text, entries, |node, field| {
        fs::File::open(class.join(node).join(field))
    })
    .map_err(super::stage(
        "missing or invalid VM ports; check the host viewer boot options",
    ))?;
    for (device, name) in ports
        .0
        .iter()
        .map(Some)
        .chain(ports.1.iter().map(Option::as_ref))
        .zip(NAMES)
    {
        if let Some(device) = device {
            device.preflight(name)?;
        }
    }
    Ok(ports)
}

#[cfg(target_os = "linux")]
pub(super) fn check_panel(clipboard: bool) -> io::Result<()> {
    devices(true, clipboard).map(drop)
}

#[cfg(target_os = "linux")]
pub(super) fn open(pointer: bool, text: bool) -> io::Result<Ports<super::Port>> {
    let ([control, input, graphics], [cursor, clipboard]) = devices(pointer, text)?;
    Ok((
        [control.open()?, input.open()?, graphics.open()?],
        [
            cursor.map(Device::open).transpose()?,
            clipboard.map(Device::open).transpose()?,
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    type Row = (&'static str, &'static str, &'static str);
    const PORTS: [Row; 4] = [
        ("vport12p3", "org.cocoaway.surface.graphics.v1\n", "241:3\n"),
        ("vport0p2", "org.cocoaway.surface.input.v1", "240:2"),
        (
            "vport0p15",
            "org.cocoaway.surface.control.v1\n",
            "240:271\n",
        ),
        ("vport0p4", "org.cocoaway.surface.cursor.v1\n", "240:4\n"),
    ];

    fn scan(pointer: bool, rows: &[Row]) -> io::Result<([Device; 3], Option<Device>)> {
        let (ports, [cursor, _]) = scan_options(pointer, false, rows)?;
        Ok((ports, cursor))
    }

    fn scan_options(pointer: bool, text: bool, rows: &[Row]) -> io::Result<Ports<Device>> {
        let entries = rows.iter().map(|row| Ok(OsString::from(row.0)));
        discover(pointer, text, entries, |node, field| {
            let row = rows.iter().find(|row| row.0 == node).unwrap();
            match field {
                "name" if row.1.is_empty() => Err(ErrorKind::NotFound.into()),
                "name" => Ok(row.1.as_bytes()),
                "dev" => Ok(row.2.as_bytes()),
                _ => panic!("unexpected attribute"),
            }
        })
    }

    #[test]
    fn named_lanes_are_order_independent_and_cursor_is_opt_in() {
        let mut rows = PORTS.to_vec();
        rows.push(("vport0p0", "", "240:0"));
        rows.push(("vport0p1", "org.cocoaway.surface.control.v10\n", "240:1"));
        let ([control, input, graphics], cursor) = scan(true, &rows).unwrap();
        assert_eq!(control.node, "vport0p15");
        assert_eq!(input.node, "vport0p2");
        assert_eq!(graphics.node, "vport12p3");
        assert_eq!(cursor.unwrap().node, "vport0p4");
        assert!(scan(false, &rows).unwrap().1.is_none());
        assert!(scan(false, &PORTS[..3]).is_ok());
        assert!(scan(true, &PORTS[..3]).is_err());
        assert!(scan(false, &PORTS[1..]).is_err());
        assert!(scan_options(true, true, &rows).is_err());
        rows.push(("vport0p91", "org.cocoaway.surface.clipboard.v1", "241:91"));
        assert!(scan_options(true, false, &rows).unwrap().1[1].is_none());
        assert_eq!(
            scan_options(true, true, &rows).unwrap().1[1]
                .as_ref()
                .unwrap()
                .node,
            "vport0p91"
        );
    }

    #[test]
    fn clipboard_check_distinguishes_driver_missing_lane_and_device_alias() {
        let e = class_error(ErrorKind::NotFound.into());
        assert!(e.to_string().contains("virtio_console"));
        assert!(
            !class_error(ErrorKind::PermissionDenied.into())
                .to_string()
                .contains("virtio_console")
        );
        let entries = std::iter::once(Ok(OsString::from("vport0p5")));
        let read = |_: &OsStr, _: &str| -> io::Result<&'static [u8]> {
            Err(ErrorKind::PermissionDenied.into())
        };
        let err = discover(true, true, entries, read).err().unwrap();
        assert_eq!(err.kind(), ErrorKind::PermissionDenied);
        assert!(err.to_string().contains("/vport0p5/name"));
        let mut rows = PORTS.to_vec();
        rows.push(("vport0p5", "org.cocoaway.surface.clipboard.v10", "240:5"));
        let err = scan_options(true, true, &rows).err().unwrap();
        assert_eq!(err.kind(), ErrorKind::NotFound);
        assert!(err.to_string().contains(NAMES[4]));
        rows.push(("vport0p6", NAMES[4], "240:2"));
        let err = scan_options(true, true, &rows).err().unwrap();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(err.to_string().contains("/dev/vport0p6"));
        assert!(scan_options(true, false, &rows).is_ok());
    }

    #[test]
    fn malformed_nodes_inexact_names_and_duplicate_lanes_fail_closed() {
        for node in [
            "tty0",
            "vportp1",
            "vport1p",
            "vport1p-1",
            "vport1p2p3",
            "../vport0p1",
        ] {
            let mut rows = PORTS;
            rows[0].0 = node;
            assert!(scan(false, &rows).is_err(), "{node}");
        }
        for name in [
            "org.cocoaway.surface.control.v10",
            "org.cocoaway.surface.control.v1 ",
            "org.cocoaway.surface.control.v1\n\n",
            "org.cocoaway.surface.control.v1\0",
        ] {
            let mut rows = PORTS;
            rows[2].1 = name;
            assert!(scan(false, &rows).is_err());
        }
        for (_, name, _) in PORTS {
            let mut rows = PORTS.to_vec();
            rows.push(("vport1p9", name, "242:9"));
            assert!(scan(true, &rows).is_err());
        }
        let mut rows = PORTS;
        rows[0].2 = "240:2\n";
        assert!(scan(false, &rows).is_err());
    }

    #[test]
    fn character_device_identity_includes_high_minor_bits() {
        let ([control, ..], _) = scan(false, &PORTS).unwrap();
        assert!(control.matches(true, 0x10_f00f));
        assert!(!control.matches(false, 0x10_f00f));
        assert!(!control.matches(true, 0xf00f));
        assert!(!control.matches(true, 0x10_f10f));
        assert!(!control.matches(true, 0x1_0010_f00f));
        let mut rows = PORTS;
        rows[2].2 = "240:271 \n";
        let ([malformed, ..], _) = scan(false, &rows).unwrap();
        assert!(!malformed.matches(true, 0x10_f00f));
    }

    #[test]
    fn discovery_bounds_reads_and_never_accepts_an_incomplete_scan() {
        let mut bytes = &[0; 128][..];
        assert_eq!(attribute(&mut bytes).unwrap().len(), 64);
        assert_eq!(bytes.len(), 64);
        let entries = (0..=MAX_ENTRIES).map(|_| Ok(OsString::from("vport0p0")));
        let result = discover(false, false, entries, |_, _| Ok(&b""[..]));
        assert_eq!(result.err().unwrap().kind(), ErrorKind::InvalidInput);
    }
}
