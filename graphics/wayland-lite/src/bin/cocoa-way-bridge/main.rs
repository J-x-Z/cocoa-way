//! Local single-client Guest Bridge. The executable and arguments never
//! come from the inherited or named private ports.
#[cfg(all(feature = "app-slot", target_os = "linux"))]
#[path = "../../../../app_slot.rs"]
mod app_slot;
mod clipboard;
#[cfg(feature = "game-session")]
mod game;
#[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
mod offer;
mod pointer;
mod port;
mod session;
#[cfg(any(target_os = "linux", test))]
mod virtio;

use cocoa_way_core::transport::{Device, Hello, LIVE, Lane, Link, START_OFFER, START_UNSUPPORTED};
use cocoa_wayland_lite::OutputConfig;
use port::Port;
use std::{
    env,
    ffi::OsString,
    fs::File,
    io::{self, ErrorKind, Read, Write},
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

const START_TIMEOUT: Duration = Duration::from_secs(5 * 60);
#[cfg(feature = "game-session")]
use game::USAGE;
#[cfg(not(feature = "game-session"))]
const USAGE: &str = "cocoa-way-bridge --capabilities | (run-fds | run-virtio [--manual-start]) [--pointer | --cursor-images [--clipboard-text [--clipboard-png]] [--popups] [--subsurfaces]] [--row-diff | --row-reuse | --rect-diff | --regions | --fused] [--capture-stats] [--keymap FILE] [--output W H SCALE MILLIHZ [--viewport-scale N]] -- /absolute/program [args...]\n\
Run unprivileged on Linux. One Wayland connection via WAYLAND_SOCKET.\n\
Panel kit: cocoa-way-bridge app [--layout us|gb|de|fr] [--paced] [--paired-motion] [--window-state] /absolute/program [args...]. Requests approval on the Mac; defaults to US with host clipboard off.\n\
--window-state: Reflect Mac fullscreen and zoom into the app with a matching viewer.\n\
--paired-motion: Offer separate unaccelerated motion on a matching viewer, only under a user-approved pointer lock.\n\
--paced: Align frame callbacks to the negotiated refresh rate for continuous animation. Leave off for interactive apps.\n\
Panel kit: cocoa-way-bridge check [--layout us|gb|de|fr] [/absolute/program]. Check local access without opening the ports or starting an app.\n\
run-fds: Inherited descriptors 3/4/5: control, input, graphics. --pointer adds feedback on fd 6.\n\
run-virtio: Discover org.cocoaway.surface.{control,input,graphics}.v1; --pointer also requires org.cocoaway.surface.cursor.v1. Use --cursor-images instead for a matched viewer with bitmap feedback. --popups opts into parent-clipped xdg-shell v1 menus. --subsurfaces flattens SHM children to the clipped root (no --fused). --viewport-scale N enables viewporter and fractional scale in 120ths with --subsurfaces; round up N/120 for the output scale.\n\
--manual-start (run-virtio only): Wait up to 5 minutes for host approval before greeting. Host cancellation exits 2. The program and arguments remain local.\n\
--clipboard-text requires --cursor-images, --keymap and a matched viewer with org.cocoaway.surface.clipboard.v1; manual UTF-8 only.\n\
--clipboard-png additionally requires --clipboard-text and explicit host opt-in; manual PNG up to 4 MiB.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Fds,
    Virtio,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rows {
    All,
    Diff,
    Reuse,
    Rect,
    Regions,
    Fused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Us,
    Gb,
    De,
    Fr,
}

impl Layout {
    const ALL: [Self; 4] = [Self::Us, Self::Gb, Self::De, Self::Fr];

    fn name(self) -> &'static str {
        match self {
            Self::Us => "us",
            Self::Gb => "gb",
            Self::De => "de",
            Self::Fr => "fr",
        }
    }

    fn parse(value: &std::ffi::OsStr) -> io::Result<Self> {
        Self::ALL
            .into_iter()
            .find(|layout| value == layout.name())
            .ok_or_else(|| invalid("expected --layout us, gb, de or fr"))
    }

    fn bytes(self) -> &'static [u8] {
        #[cfg(all(target_os = "linux", feature = "panel-keymap"))]
        match self {
            Self::Us => include_bytes!(concat!(env!("OUT_DIR"), "/panel-us.xkb")),
            Self::Gb => include_bytes!(concat!(env!("OUT_DIR"), "/panel-gb.xkb")),
            Self::De => include_bytes!(concat!(env!("OUT_DIR"), "/panel-de.xkb")),
            Self::Fr => include_bytes!(concat!(env!("OUT_DIR"), "/panel-fr.xkb")),
        }
        #[cfg(not(all(target_os = "linux", feature = "panel-keymap")))]
        &[]
    }
}

#[derive(Debug, PartialEq)]
enum Keymap {
    File(PathBuf),
    Panel(Layout),
}

impl Keymap {
    fn open(&self) -> io::Result<File> {
        match self {
            Self::File(path) => File::open(path),
            #[cfg(all(target_os = "linux", feature = "panel-keymap"))]
            Self::Panel(layout) => {
                use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, memfd_create};
                use std::io::Seek;
                let bytes = layout.bytes();
                if bytes.is_empty() {
                    return Err(io::Error::new(
                        ErrorKind::Unsupported,
                        format!(
                            "layout {} unavailable in this kit; see --capabilities",
                            layout.name()
                        ),
                    ));
                }
                let fd = memfd_create(
                    c"cocoa-way-keymap",
                    MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
                )?;
                let mut file = File::from(fd);
                file.write_all(bytes)?;
                file.rewind()?;
                fcntl_add_seals(
                    &file,
                    SealFlags::SEAL | SealFlags::GROW | SealFlags::SHRINK | SealFlags::WRITE,
                )?;
                Ok(file)
            }
            #[cfg(not(all(target_os = "linux", feature = "panel-keymap")))]
            Self::Panel(_) => Err(invalid(
                "app needs the Linux panel kit bridge; alternatively use run-virtio --manual-start --cursor-images --keymap FILE",
            )),
        }
    }
}

struct Options {
    source: Source,
    manual_start: bool,
    #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
    offer: Option<offer::Offer>,
    panel_clock: bool,
    #[cfg(feature = "app-slot")]
    slot: std::cell::Cell<Option<cocoa_way_core::raster::slot::Slot>>,
    #[cfg(feature = "app-slot")]
    private_display: bool,
    pointer: bool,
    subsurfaces: bool,
    device: Device,
    rows: Rows,
    stats: bool,
    program: PathBuf,
    args: Vec<OsString>,
    keymap: Option<Keymap>,
    output: Option<OutputConfig>,
    viewport_scale: Option<u32>,
}

const APPLICATION_KIT: bool = cfg!(all(
    feature = "panel-keymap",
    not(feature = "app-slot"),
    not(feature = "game-session")
));

fn panel_capabilities() -> &'static str {
    if !APPLICATION_KIT {
        ""
    } else if cfg!(target_os = "linux") {
        r#","panel_clipboard":true,"panel_decorations":true,"panel_clipboard_check":true"#
    } else {
        r#","panel_clipboard":false,"panel_decorations":false,"panel_clipboard_check":false"#
    }
}

#[derive(Default)]
struct PanelFlags {
    layout: Option<Layout>,
    clipboard: bool,
}

impl PanelFlags {
    fn consume(
        &mut self,
        args: &mut std::iter::Peekable<impl Iterator<Item = OsString>>,
    ) -> io::Result<bool> {
        match args.peek().and_then(|s| s.to_str()) {
            Some("--layout") if self.layout.is_none() => {
                args.next();
                self.layout = Some(Layout::parse(
                    &args.next().ok_or_else(|| invalid("missing panel layout"))?,
                )?);
            }
            Some("--clipboard") if APPLICATION_KIT && cfg!(any(target_os = "linux", test)) => {
                if self.clipboard {
                    return Err(io::Error::new(
                        ErrorKind::InvalidInput,
                        ClipboardHint("duplicate --clipboard"),
                    ));
                }
                args.next();
                self.clipboard = true;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

fn panel_options(program: PathBuf, flags: PanelFlags) -> Options {
    Options {
        source: Source::Virtio,
        manual_start: true,
        #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
        offer: None,
        panel_clock: false,
        #[cfg(feature = "app-slot")]
        slot: Default::default(),
        #[cfg(feature = "app-slot")]
        private_display: false,
        pointer: true,
        subsurfaces: true,
        device: if flags.clipboard {
            Device::PanelClipboard
        } else {
            Device::Panel
        },
        rows: Rows::Rect,
        stats: false,
        program,
        args: Vec::new(),
        keymap: Some(Keymap::Panel(flags.layout.unwrap_or(Layout::Us))),
        output: None,
        viewport_scale: None,
    }
}

fn invalid(msg: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, msg)
}

fn stage(label: &'static str) -> impl FnOnce(io::Error) -> io::Error {
    move |e| io::Error::new(e.kind(), format!("{label}: {e}"))
}

fn parse(args: impl Iterator<Item = OsString>) -> io::Result<Options> {
    #[cfg(feature = "game-session")]
    {
        let argv: Vec<_> = args.collect();
        if !game::prepared(&argv) {
            return Err(invalid(USAGE));
        }
        let mut options = parse_options(argv.into_iter())?;
        if !options.private_display
            || !matches!(options.device, Device::PanelWindow { paired: true })
        {
            return Err(invalid("expected private game display"));
        }
        options.device = Device::ManagedGame;
        Ok(options)
    }
    #[cfg(not(feature = "game-session"))]
    parse_options(args)
}

fn parse_options(mut args: impl Iterator<Item = OsString>) -> io::Result<Options> {
    let source = match args.next().as_deref().and_then(|a| a.to_str()) {
        #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
        Some("offer") if cfg!(any(target_os = "linux", test)) => return offer::parse(args),
        Some("app") => {
            let mut args = args.peekable();
            let mut panel_clock = false;
            let mut paired = false;
            let mut window_state = false;
            let mut flags = PanelFlags::default();
            #[cfg(feature = "app-slot")]
            let mut private_display = false;
            loop {
                if flags.consume(&mut args)? {
                    continue;
                }
                match args.peek().and_then(|s| s.to_str()) {
                    #[cfg(feature = "app-slot")]
                    Some("--private-display") if !private_display => private_display = true,
                    Some("--paced") if !panel_clock => panel_clock = true,
                    Some("--paired-motion") if !paired => paired = true,
                    Some("--window-state") if !window_state => window_state = true,
                    _ => break,
                }
                args.next();
            }
            if flags.clipboard && (paired || window_state) {
                return Err(invalid(
                    "--clipboard cannot be combined with --paired-motion or --window-state",
                ));
            }
            let program = PathBuf::from(args.next().ok_or_else(|| invalid(USAGE))?);
            if !program.is_absolute() {
                return Err(invalid("app requires an absolute Linux executable path"));
            }
            #[cfg(all(feature = "app-slot", not(feature = "game-session")))]
            if private_display
                && (!cfg!(any(target_os = "linux", test))
                    || !window_state
                    || !paired
                    || panel_clock
                    || flags.layout.is_some()
                    || program != std::path::Path::new("/bin/bash")
                    || args
                        .peek()
                        .is_none_or(|s| s != "/host/Games/fex/pe/window.sh"))
            {
                return Err(invalid(
                    "private display is restricted to the offline Wine lab",
                ));
            }
            let panel = panel_options(program, flags);
            return Ok(Options {
                panel_clock,
                #[cfg(feature = "app-slot")]
                private_display,
                device: match (window_state, paired) {
                    (true, _) => Device::PanelWindow { paired },
                    (false, true) => Device::PanelMotion,
                    _ => panel.device,
                },
                stats: cfg!(feature = "app-slot")
                    && panel_clock
                    && std::env::var_os("CW_SLOT_PROFILE").is_some_and(|s| s == "1"),
                args: args.collect(),
                ..panel
            });
        }
        Some("run-fds") => Source::Fds,
        Some("run-virtio") => Source::Virtio,
        _ => return Err(invalid(USAGE)),
    };
    let mut keymap = None;
    let mut output = None;
    let mut viewport_scale = None;
    let mut manual_start = false;
    let mut pointer = false;
    let mut images = false;
    let mut text = false;
    let mut png = false;
    let mut popups = false;
    let mut subsurfaces = false;
    let mut rows = Rows::All;
    let mut stats = false;
    loop {
        match args.next().as_deref().and_then(|a| a.to_str()) {
            Some("--keymap") if keymap.is_none() => {
                let path = PathBuf::from(args.next().ok_or_else(|| invalid(USAGE))?);
                if !path.is_absolute() {
                    return Err(invalid("use an absolute expanded XKB keymap path"));
                }
                keymap = Some(Keymap::File(path));
            }
            Some("--viewport-scale") if viewport_scale.is_none() => {
                viewport_scale = Some(
                    args.next()
                        .and_then(|x| x.to_str()?.parse::<u32>().ok())
                        .filter(|n| (120..=1920).contains(n))
                        .ok_or_else(|| invalid("expected scale in 120ths (120..1920)"))?,
                );
            }
            Some("--output") if output.is_none() => {
                let mut number = || {
                    args.next()
                        .and_then(|x| x.to_str()?.parse::<u32>().ok())
                        .filter(|&v| v > 0 && v <= i32::MAX as u32)
                        .ok_or_else(|| invalid("invalid output mode"))
                };
                let mode = OutputConfig {
                    width: number()?,
                    height: number()?,
                    scale: number()?,
                    refresh_millihz: number()?,
                };
                if mode.scale > 16 || mode.scale > mode.width.min(mode.height) {
                    return Err(invalid("unsupported output scale"));
                }
                output = Some(mode);
            }
            Some("--manual-start") if source == Source::Virtio && !manual_start => {
                manual_start = true;
            }
            Some("--pointer") if !pointer => pointer = true,
            Some("--clipboard-text") if !text => text = true,
            Some("--clipboard-png") if !png => png = true,
            Some("--popups") if !popups => popups = true,
            Some("--subsurfaces") if !subsurfaces => subsurfaces = true,
            Some("--cursor-images") if !pointer && source == Source::Virtio => {
                pointer = true;
                images = true;
            }
            Some("--row-diff") if rows == Rows::All => rows = Rows::Diff,
            Some("--row-reuse") if rows == Rows::All => rows = Rows::Reuse,
            Some("--rect-diff") if rows == Rows::All => rows = Rows::Rect,
            Some("--regions") if rows == Rows::All => rows = Rows::Regions,
            Some("--fused") if rows == Rows::All => rows = Rows::Fused,
            Some("--capture-stats") if !stats => stats = true,
            Some("--") => break,
            _ => return Err(invalid(USAGE)),
        }
    }
    let program = PathBuf::from(args.next().ok_or_else(|| invalid(USAGE))?);
    if popups && !images {
        return Err(invalid("--popups requires run-virtio --cursor-images"));
    }
    if subsurfaces && (!images || rows == Rows::Fused) {
        return Err(invalid(
            "--subsurfaces requires run-virtio --cursor-images without --fused",
        ));
    }
    if let Some(preferred) = viewport_scale
        && (!subsurfaces || !output.is_some_and(|mode| mode.scale == preferred.div_ceil(120)))
    {
        return Err(invalid(
            "--viewport-scale requires --subsurfaces and --output with the rounded-up scale",
        ));
    }
    if png && !text {
        return Err(invalid("--clipboard-png requires --clipboard-text"));
    }
    if text && (!images || keymap.is_none()) {
        return Err(invalid(
            "--clipboard-text requires run-virtio --cursor-images --keymap FILE",
        ));
    }
    if !program.is_absolute() || (stats && !matches!(rows, Rows::Regions | Rows::Fused)) {
        return Err(invalid("expected absolute client path"));
    }
    Ok(Options {
        source,
        manual_start,
        #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
        offer: None,
        panel_clock: false,
        #[cfg(feature = "app-slot")]
        slot: Default::default(),
        #[cfg(feature = "app-slot")]
        private_display: false,
        pointer,
        subsurfaces,
        device: match (popups, text) {
            (true, true) if png => Device::MenusTextPng,
            (false, true) if png => Device::TextPng,
            (true, true) => Device::MenusText,
            (true, false) => Device::Menus,
            (false, true) => Device::Text,
            (false, false) if images => Device::Icons,
            _ => Device::Basic,
        },
        rows,
        stats,
        program,
        args: args.collect(),
        keymap,
        output,
        viewport_scale,
    })
}

fn negotiate(meta: &mut (impl Read + Write), pointer: bool, device: Device) -> io::Result<Link> {
    let mut data = [0; 24];
    meta.read_exact(&mut data)?;
    let request = Hello::decode(&data).map_err(|_| invalid("invalid CWT1 hello"))?;
    // A host without this extension sees precisely the original CWT1 stream.
    let mut lanes = LIVE | if pointer { Lane::Cursor.bit() } else { 0 };
    use cocoa_way_core::transport::{TOPLEVELS, WINDOW_ACTIONS};
    lanes |= request.lanes & (TOPLEVELS | WINDOW_ACTIONS);
    if pointer && device == Device::Basic {
        lanes |= request.lanes & cocoa_way_core::transport::RELATIVE_PAIR;
    }
    lanes |= device.required();
    let reply = Hello {
        session: request.session,
        lanes,
        required: lanes,
        max_chunk: 256 << 10,
    };
    let link = reply
        .agree_device(request, device)
        .map_err(|_| invalid("incompatible CWT1 lanes"))?;
    meta.write_all(
        &reply
            .encode()
            .map_err(|_| invalid("invalid CWT1 selection"))?,
    )?;
    meta.flush()?;
    Ok(link)
}

fn approve(control: &mut Port, options: &mut Options, timeout: Duration) -> io::Result<bool> {
    if !options.manual_start {
        return Ok(true);
    }
    let frame: &[u8] = START_OFFER;
    #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
    let frame = match &options.offer {
        Some(offer) => offer.frame()?,
        None => frame,
    };
    control
        .write_all(frame)
        .map_err(stage("send start offer"))?;
    let byte = control
        .read_byte_until(Instant::now() + timeout)
        .map_err(stage("wait for manual start"))?;
    if byte == 0 {
        return Ok(false);
    }
    #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
    if let Some(offer) = &mut options.offer {
        options.program = offer.select(byte)?;
        return Ok(true);
    }
    match byte {
        0x01 => Ok(true),
        START_UNSUPPORTED => Err(io::Error::new(
            ErrorKind::InvalidData,
            "enable --manual-start on the VM worker as well as the bridge",
        )),
        _ => Err(io::Error::new(
            ErrorKind::InvalidData,
            "invalid manual start byte",
        )),
    }
}

// None means the host explicitly cancelled, not a transport failure.
fn handshake(
    control: &mut Port,
    options: &mut Options,
    start_timeout: Duration,
) -> io::Result<Option<Link>> {
    if options.source == Source::Virtio {
        if !approve(control, options, start_timeout)? {
            return Ok(None);
        }
        control
            .write_all(options.device.greeting())
            .map_err(stage("send readiness"))?;
    }
    negotiate(control, options.pointer, options.device)
        .map(Some)
        .map_err(stage("transport hello"))
}

fn unprivileged() -> io::Result<()> {
    if rustix::process::getuid().is_root() || rustix::process::geteuid().is_root() {
        return Err(invalid("run the bridge as an unprivileged user"));
    }
    Ok(())
}

fn panel_program(program: &std::path::Path) -> io::Result<()> {
    use rustix::fs::{Access, access};
    if !program.is_absolute() {
        return Err(invalid("expected an absolute Linux executable path"));
    }
    if !program
        .metadata()
        .map_err(stage("cannot find or inspect the Linux application"))?
        .is_file()
    {
        return Err(invalid(
            "the Linux application must be a regular executable file",
        ));
    }
    access(program, Access::EXEC_OK).map_err(|e| {
        stage("cannot execute the Linux application; check execute permission and noexec mounts")(
            e.into(),
        )
    })
}

fn check_options(args: &[OsString]) -> io::Result<(Layout, bool)> {
    let mut args = args.iter().cloned().peekable();
    let mut flags = PanelFlags::default();
    while flags.consume(&mut args)? {}
    if let Some(program) = args.next() {
        if args.next().is_some() || program.as_encoded_bytes().starts_with(b"-") {
            return Err(invalid(
                "check accepts panel options followed by at most one absolute program path and no arguments",
            ));
        }
        panel_program(program.as_ref())?;
    }
    Ok((flags.layout.unwrap_or(Layout::Us), flags.clipboard))
}

fn check_panel(args: &[OsString]) -> io::Result<ExitCode> {
    #[cfg(feature = "game-session")]
    if !matches!(args, [program] if program == "/bin/bash") {
        return Err(invalid(USAGE));
    }
    unprivileged()?;
    let (layout, clipboard) = check_options(args)?;
    Keymap::Panel(layout).open()?;
    #[cfg(target_os = "linux")]
    virtio::check_panel(clipboard)?;
    let count = if clipboard { "five" } else { "four" };
    println!(
        "Local {} keymap and {count} VirtIO port permissions OK. No VM connection or app started.",
        layout.name().to_ascii_uppercase()
    );
    Ok(ExitCode::SUCCESS)
}

// Offers redact runtime errors, including local paths. Only pass fixed hints.
#[derive(Debug)]
struct ClipboardHint(&'static str);

impl std::fmt::Display for ClipboardHint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for ClipboardHint {}

fn port_error(device: Device, error: io::Error) -> io::Error {
    if device == Device::PanelClipboard {
        io::Error::new(
            error.kind(),
            ClipboardHint(
                "--clipboard requires five VirtIO ports: enable Manual Clipboard in App Windows Startup Options on the Mac for this boot and check Linux read/write access to org.cocoaway.surface.clipboard.v1",
            ),
        )
    } else {
        error
    }
}

#[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
fn offer_error(error: io::Error) -> io::Error {
    if error
        .get_ref()
        .is_some_and(|cause| cause.is::<ClipboardHint>())
    {
        error
    } else {
        io::Error::new(error.kind(), "panel offer failed")
    }
}

fn run(mut options: Options) -> io::Result<ExitCode> {
    unprivileged()?;
    #[cfg(feature = "game-session")]
    game::offline()?;
    // Allocate before the start offer. Only the matched in-VM launcher
    // supplies this slot, never an application or a descriptor from argv.
    #[cfg(all(feature = "game-slot", target_os = "linux"))]
    {
        if options.device != Device::ManagedGame || options.source != Source::Virtio {
            return Err(invalid("expected a managed game"));
        }
        options.slot.set(Some(
            app_slot::managed_guest().map_err(stage("create the shared game frame"))?,
        ));
        options.device = Device::ManagedSlot;
    }
    let single_panel = matches!(options.keymap, Some(Keymap::Panel(_)));
    #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
    let single_panel = single_panel && options.offer.is_none();
    if single_panel {
        panel_program(&options.program)?;
    }
    let keymap = || {
        options
            .keymap
            .as_ref()
            .map(Keymap::open)
            .transpose()
            .map_err(stage("keyboard map"))
    };
    let ([mut control, input, graphics], extra, keymap) = match options.source {
        Source::Fds if !cfg!(target_os = "linux") => {
            return Err(invalid("run-fds requires a Linux guest"));
        }
        Source::Fds => {
            // Claim inherited descriptors before opening any local files.
            let (ports, cursor) = Port::inherited(options.pointer)?;
            (ports, [cursor, None], keymap()?)
        }
        #[cfg(target_os = "linux")]
        Source::Virtio => {
            let map = keymap()?;
            let (ports, extra) =
                virtio::open(options.pointer, options.device.text()).map_err(|e| {
                    match e.kind() {
                        ErrorKind::NotFound | ErrorKind::PermissionDenied => {
                            port_error(options.device, e)
                        }
                        _ => e,
                    }
                })?;
            (ports, extra, map)
        }
        #[cfg(not(target_os = "linux"))]
        Source::Virtio => return Err(invalid("run-virtio requires a Linux guest")),
    };
    if matches!(options.source, Source::Virtio) {
        let deadline = Instant::now() + Duration::from_secs(1);
        for (label, port) in [
            ("connect control port", Some(&control)),
            ("connect input port", Some(&input)),
            ("connect graphics port", Some(&graphics)),
            ("connect cursor port", extra[0].as_ref()),
        ] {
            if let Some(port) = port {
                port.wait_connected(deadline).map_err(stage(label))?;
            }
        }
        if let Some(clipboard) = &extra[1] {
            clipboard
                .wait_connected(deadline)
                .map_err(stage("connect clipboard port"))
                .map_err(|e| port_error(options.device, e))?;
        }
    }
    let Some(link) = handshake(&mut control, &mut options, START_TIMEOUT)? else {
        eprintln!("cocoa-way-bridge: host cancelled manual start; no application launched");
        return Ok(ExitCode::from(2));
    };
    if link.output_mode() {
        let mut bytes = [0; OutputConfig::LEN];
        control
            .read_exact(&mut bytes)
            .map_err(stage("read panel display mode"))?;
        let output = OutputConfig::decode(&bytes, link)
            .map_err(|_| invalid("invalid panel display mode"))?;
        #[cfg(feature = "game-session")]
        let output = game::game_monitor(output);
        options.viewport_scale = Some(output.scale * 120);
        options.output = Some(output);
        if options.panel_clock {
            eprintln!("CW_PANEL_PACING {}", output.refresh_millihz);
        }
    } else if options.panel_clock {
        return Err(invalid("--paced requires the panel display mode"));
    }
    // Approval can take minutes. Recheck before handing off to Wine.
    #[cfg(feature = "game-session")]
    game::offline()?;
    session::run(options, keymap, link, control, input, graphics, extra)
}

#[cfg(all(feature = "app-slot", any(target_os = "linux", test)))]
fn slot_options(
    args: &[OsString],
) -> io::Result<(Options, u32, u64, cocoa_way_core::raster::slot::Capacity)> {
    let [resource, offset, rest @ ..] = args else {
        return Err(invalid(USAGE));
    };
    use cocoa_way_core::raster::slot::Capacity;
    let resource = resource
        .to_str()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&n| n != 0)
        .ok_or_else(|| invalid("invalid staging resource"))?;
    let offset = offset
        .to_str()
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(|| invalid("invalid staging offset"))?;
    let mut args = rest.iter().cloned().peekable();
    let capacity = if args.next_if(|s| s == "--hd").is_some() {
        Capacity::Hd
    } else {
        Capacity::Small
    };
    #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
    if args.peek().is_some_and(|verb| verb == "offer") {
        return Err(invalid("panel choices cannot use a staging slot"));
    }
    let mut options = parse(args)?;
    if options.private_display {
        return Err(invalid(
            "PRIME staging and Wine registration cannot be combined",
        ));
    }
    options.device = match (offset, capacity, options.panel_clock, options.device) {
        (0, Capacity::Small, false, Device::PanelWindow { paired: true }) => Device::GameSlot,
        (0, ..) => return Err(invalid("PRIME requires app --window-state --paired-motion")),
        (_, _, true, Device::Panel) => Device::PanelSlot,
        _ => return Err(invalid("expected the paced panel kit")),
    };
    Ok((options, resource, offset, capacity))
}

#[cfg(all(feature = "app-slot", target_os = "linux"))]
fn run_slot(args: &[OsString]) -> io::Result<ExitCode> {
    let (options, resource, offset, capacity) = slot_options(args)?;
    unprivileged()?;
    // Keep the exporting DRM file alive across the entire app session,
    // even if the transfer worker drops its PRIME mapping earlier.
    let _render = (offset == 0).then(app_slot::render_node).transpose()?;
    let slot = app_slot::guest(resource, offset, capacity)?;
    options.slot.set(Some(slot));
    run(options)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() == 1 {
        match args[0].to_str() {
            Some("--help") => {
                println!("{USAGE}");
                #[cfg(all(
                    target_os = "linux",
                    feature = "panel-keymap",
                    not(feature = "game-session")
                ))]
                println!(
                    "Panel kit: cocoa-way-bridge offer [--layout us|gb|de|fr] /absolute/program [...]. Offer 1-8 local applications without arguments for one selection."
                );
                if APPLICATION_KIT && cfg!(target_os = "linux") {
                    println!(
                        "App and offer: supporting Wayland apps can use the native title bar (xdg-decoration v1)."
                    );
                    println!(
                        "For this boot only, enable Manual Clipboard in App Windows Startup Options on the Mac, then use:\n  \
                         cocoa-way-bridge check --clipboard [--layout us|gb|de|fr] [/absolute/program] (five local permissions only; no ports opened)\n  \
                         cocoa-way-bridge app --clipboard [--layout us|gb|de|fr] [--paced] /absolute/program [args...]\n  \
                         cocoa-way-bridge offer --clipboard [--layout us|gb|de|fr] /absolute/program [...]\n\
                         Focused window only: Cmd+Shift+C/V for text, add Option for PNG. Not compatible with --window-state or --paired-motion."
                    );
                }
                return ExitCode::SUCCESS;
            }
            Some("--capabilities") => {
                if cfg!(feature = "game-session") {
                    println!(
                        r#"{{"version":1,"transport":"CWT1","game_session":{},"run_fds":false,"run_virtio":false,"panel_app":false,"network_listener":false,"manual_start":"required"}}"#,
                        cfg!(target_os = "linux")
                    );
                    return ExitCode::SUCCESS;
                }
                let layouts: Vec<_> = Layout::ALL
                    .into_iter()
                    .filter(|layout| !layout.bytes().is_empty())
                    .map(Layout::name)
                    .collect();
                println!(
                    r#"{{"version":1,"transport":"CWT1","surface":"SurfaceCommitV1","run_fds":{0},"run_virtio":{0},"panel_app":{1},"panel_check":{1},"panel_choices":{1}{3},"panel_layouts":{2:?},"panel_output":"OUT1","panel_pacing":"opt-in","panel_window_state":"opt-in","manual_start":"run-virtio-opt-in","wayland_socket":true,"clients":1,"shm":["xrgb8888","argb8888"],"row_diff":"opt-in","row_reuse":"opt-in","rect_diff":"opt-in","regions":"opt-in","fused":"opt-in","capture_stats":"regions-or-fused","toplevel":true,"window_actions":"negotiated","popup":"opt-in-clipped-v1","subsurface":"opt-in-root-clipped-shm-v1","output":"fixed-optional","wp_viewporter":1,"wp_fractional_scale_manager_v1":1,"viewport":"panel-output-or-opt-in","pointer":true,"pointer_feedback":"optional-fd6","cursor_shape":1,"cursor_images":"run-virtio-opt-in","relative_pointer":1,"paired_motion":"negotiated-locked-only","pointer_lock":"host-approval","keyboard":"requires-keymap","selection":"guest-local-with-keymap","host_clipboard":"manual-utf8-opt-in","clipboard_limit":65536,"clipboard_png":"manual-opt-in","clipboard_png_limit":4194304,"network_listener":false,"gpu_import":false}}"#,
                    cfg!(target_os = "linux"),
                    cfg!(all(target_os = "linux", feature = "panel-keymap")),
                    layouts,
                    panel_capabilities()
                );
                return ExitCode::SUCCESS;
            }
            _ => (),
        }
    }
    let result = match args.first().and_then(|s| s.to_str()) {
        Some("check") => check_panel(&args[1..]),
        #[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
        Some("offer") => unprivileged()
            .and_then(|()| parse(args.into_iter()))
            .and_then(run)
            .map_err(offer_error),
        #[cfg(all(feature = "app-slot", target_os = "linux"))]
        Some("slot-lab") if !cfg!(feature = "game-session") => run_slot(&args[1..]),
        _ => parse(args.into_iter()).and_then(run),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("cocoa-way-bridge: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
